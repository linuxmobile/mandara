# Configuration

Everything you can see or feel in Mandara is a setting: sizes, spacing,
corner radii, opacity, colours, fonts, animation springs, delays and
timeouts, refresh intervals, positions, alert thresholds, list lengths and
behaviour switches. Each one has a Studio control (with a sensible default,
a bounded range and a reset), takes effect live, and is stored in
`~/.config/mandara/config.toml`. Studio's search finds every setting by its
label or help text.

What stays fixed covers protocol and file-format values (Wayland, D-Bus,
IPC, greetd, PAM, API paths), maths and physics constants, safety bounds (a
slider's own min / max, memory caps, input validation, network timeouts) and
demo timings. Those are named constants, with a comment saying why each is
fixed. They are never bare numbers. A test keeps it that way (see
[Guard](#guard)).

## How a setting is stored

| Kind            | Where                                                                | Read by                                                                             |
| --------------- | -------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| Shell settings  | a table per area: `[bar]`, `[panels]`, `[lock]`, `[notifications]` … | the shell, from the current config snapshot                                         |
| Plugin settings | `[plugins.settings.<plugin-id>]`                                     | that plugin; shown in its settings modal (Studio → Plugins → the plugin → Settings) |

Numbers outside a setting's range are clamped to it, so a hand-edited value
never breaks the layout.

### Defaults and upgrades

A changed default only affects new installs. Two tables record which
defaults they were written for, and an older config is brought forward on
load (in memory; the next write saves it), never losing what it had on:

| Key                              | Since | What an older config gets                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| -------------------------------- | ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `[plugins] defaults_version = 1` | 0.2   | Fifteen built-ins became opt-in (containers, services, drives, updates, process hunter, authenticator, soundscapes, world clock, network speed, color picker, Pomodoro, notes, to-do, privacy, app installer) and Wallhaven and cursor themes became the opt-in `wallhaven` and `cursors` plugins. A config without the key keeps each of these on (written into `enabled`) unless it had switched it off or removed it; `wallhaven` is on when the old `wallpaper.wallhaven` was, `cursors` when any `compositor.input.cursor.*` was set. |
| `[integrations] version = 1`     | 0.2   | Every app theme (and compositor borders) is off by default. A table still exactly at the 0.1 defaults is recorded as off and the files 0.1 wrote stay as they were; a table you had changed keeps every value. Compositor borders keep their value (they live in Mandara's own drop-in).                                                                                                                                                                                                                                                   |
| `[integrations.app_themes] sources` | 0.62 | The community and official template catalogs ship inside Mandara. A source exactly as older versions saved the default reads the built-in catalog with the same id and name, so enabled templates stay enabled and keep working as installed; the first update of one from the built-in catalog needs a fresh review. The file keeps that form, so an older version still reads it. A source pinned to another commit or with any address of its own, and sources you added elsewhere, are unchanged. |

`[plugins] enabled` lists opt-in plugins you switched on. `disabled` lists
the ones you switched off. A plugin in neither follows its default. Exports
(`config export --changes-only`) keep these version keys. Imports of older
exports are upgraded the same way. An import (and applying a profile) never
changes `[plugins]` `grants`, `enabled` or `disabled`. Those stay as they
are on this machine.
Permissions are given in Studio → Plugins.

When `config.toml` has a value this version can't read (a typo, or a setting
from a newer version after a downgrade), Mandara keeps every other value. It
puts the unreadable ones back to their defaults. It also shows a notification
naming them. Your original file is kept beside it as
`config.toml.invalid-<hash>`. The repaired settings are written with the next
change you make.

A file that isn't TOML at all is not loaded. Defaults run in memory. Nothing
is saved over the file until it is fixed (Studio → Maintenance → Config can
rewrite it). Keys a newer version added that this one doesn't know are
carried along when it saves. Comments in the file are not kept. Mandara
rewrites the file on every save.

### App theming (`[integrations]`)

`ghostty`, `gtk4` (GTK 3 / 4 and libadwaita), `qt6` (qt5ct / qt6ct),
`kvantum`, `kvantum_apply`, `zed`, `fuzzel`, `btop`, `kitty`, `foot`,
`alacritty`, `wezterm`, `helix`, `neovim`, `firefox`, `vesktop`, `kde` and
`compositor_borders`, all `false` by default. While an app is off Mandara
writes nothing for it outside `~/.config/mandara` and `~/.cache/mandara`.
Switched on, Mandara writes its own theme file. It first backs up anything
already at that path that isn't Mandara's, to `<file>.mandara-backup`. Or it
adds one include line to the app's config, backing the file up once first.
Mandara records what it did in `~/.config/mandara/generated/app-themes.toml`.

Switched off, it takes back exactly that. The line or block goes. Files it
created go if you didn't edit them. Replaced files come back from their
backup. Kvantum's link and selection are undone. `mandara msg config get <pointer>` and
`mandara msg config set <pointer> <value>` reach the same keys as JSON
pointers (for example `/plugins/settings/resources/refresh_ms`).

### Custom keyboard shortcuts

Open **Studio → Keyboard shortcuts → Mandara**, add a starting action under **Add a
shortcut**, capture the keys, and switch the row to **Program** for a custom
command. Chords already owned by your compositor are shown as taken and
are left alone.

The **Compositor** tab edits existing native bindings from the compositor
running this session, including supported included files. Select a row and
edit its individual values; changes wait for **Save**. Mandara preserves the
rest of the file, comments and symlinks, takes a timestamped backup, checks
the edit and offers **Undo**. Files changed since the scan must be refreshed
before saving. Bindings built by executable code stay read-only; scanning
never runs your configuration scripts. See [Studio's shortcut editor](studio.md#system).

Discovery follows the compositor's launch arguments and environment, including
Niri's `NIRI_CONFIG`, Sway's reported active file and labwc's merged config
directories. Read-only sources remain visible with an explanation. KWin
conflicts include alternative shortcuts, punctuation and the first key of a
multi-key sequence. Sway includes share their variables and binding modes.
Environment variables containing several include paths follow Sway's native
word splitting and quoting, without executing command substitutions.
Escaped dollar references remain available to environment expansion, and nested
quotes preserve filenames containing spaces.
Sway commands stored in variables can include other files too; their bindings
take part in the same conflict checks. Numeric filename escapes preserve Sway's
native handling of the remaining path.
Labwc lists direct keyboard bindings; unsupported nested key chains stay
untouched and do not become editable shortcuts.
Niri's `Mod` follows the merged input settings and its native nested-session
behaviour. Boolean options retain Niri's KDL v1 syntax. Missing Niri includes
marked `optional=true` are skipped; other read errors still stop a save.
Inline and multiline bindings use the same native KDL reader.
MangoWM conflict checks follow both legacy and TOML sources, keeping bindings
in their native modes rather than treating every mode as active together.
Repeated MangoWM includes are read in their current mode; recursive includes
stop the save with an explanation.
When several modes load Mandara's managed file, conflicts in each mode are kept.
For River, this editor applies selected mappings live through `riverctl map`
and `riverctl unmap`, with Undo. It leaves `init` unchanged. Scanning and
validation never execute the program.
If a River mapping's mode, modifiers or key cannot be resolved, other edits
are locked too. The editor cannot safely displace an unknown live mapping.
Shell control flow, sourced scripts and startup programs can hide further
mappings, so their River configurations stay read-only.
Repeated literal mappings on the same chord are also locked so moving an
earlier entry cannot remove the later active mapping.
Native scans bound bindings, stored variables and expanded values. An
over-budget source reports an error instead of silently omitting shortcuts.
Managed companion files use the same bounded, regular-file reads. Legacy
Hyprland validation preserves variable assignments and includes in their
native order, including repeated includes and inherited submaps, without
running startup commands. A submap named `default` remains separate from the
default binding scope. Linked Lua companion files keep their Lua syntax even
when their destination has no extension. Sway limits the total retained expansion data as
well as each individual value. Continued includes are resolved. Continued
bindings remain visible and read-only so their formatting stays intact.
If Linux restricts the compositor's environment, discovery falls back to the
current user's configuration environment. Absolute launch overrides and
Sway's reported config retain precedence. A relative override is refused
when the compositor's working directory cannot be read safely.
Window controls also follow the compositor's advertised capabilities; an
unavailable action stays dimmed with a reason.

In TOML, a program action uses `kind = "spawn"` (`"exec"` is also accepted
when reading an existing config). For Hyprland 0.57 or newer, custom
`hyprctl` commands must use its Lua dispatchers. For example:

```toml
[[compositor.keybinds]]
mods = ["super"]
key = "h"
[compositor.keybinds.action]
kind = "spawn"
value = "hyprctl dispatch 'hl.dsp.focus({ direction = \"l\" })'"
```

For moving a window, use `hl.dsp.window.move({ direction = "l" })`; for a
workspace, use `hl.dsp.focus({ workspace = 2 })`. Split direction uses
`hl.dsp.layout("togglesplit")`. Mandara preserves a program command exactly
as entered, so update old `hyprctl dispatch
movefocus l` commands to Hyprland's current syntax. See the official
[Hyprland dispatcher reference](https://wiki.hypr.land/configuring/core/dispatchers/).

### Studio appearance

**Themes → Studio** stores its own appearance in `[studio]`: the selected
`look`, palette (`theme`), component designs (`style`), `typography`,
`motion` and window geometry (`frame`). Desktop Looks and wallpaper changes
leave this snapshot intact. Existing configurations without `[studio]`
keep following the shell. **Follow the shell** returns to that behaviour.
Choose a preset first, then open **Studio design** in **Themes → Components**
to refine its controls, fonts, colours and frame. See [Studio Looks](studio.md#studios-own-look).

An independent snapshot starts with the Mandara preset. `look` accepts
`mandara`, `cupertino-glass`, `yaru`, `gtk`, `arcade`, `comic`, `paper`,
`telemetry` or `terminal`; changing this label alone does not apply a preset.
Use the Studio picker or `studio look apply` to save its complete recipe.
`theme` starts dark, with a coastal seed, `tonal-spot`, neutral adjustments
and a 450 ms transition. `style` starts with Classic components.
`typography` uses the bundled Google Sans Flex for interface and display
text, the desktop's monospace for code, at weight 400 and no letter
roundness (`typography.roundness` bends variable faces such as Google Sans
Flex). `typography.sync` (system font sync) is off by
default. `motion` starts at stiffness 280, damping 24 and mass 1, with
reduced motion off and the Expressive Material motion scheme. These tables reuse the shell's named choices and control ranges.

Frame measurements are logical pixels. Studio clamps hand-edited values to
these ranges:

| `studio.frame` key                   | Mandara preset | Range / choices                                                                      |
| ------------------------------------ | -------------- | ------------------------------------------------------------------------------------ |
| `design`                             | `classic`      | `classic`, `glass`, `header`, `chassis`, `console`, `comic`, `editorial`, `terminal` |
| `header_accent`, `controls_at_start` | `false`        | Boolean                                                                              |
| `opacity`                            | 1              | 0.5–1                                                                                |
| `inset`, `sidebar_inset`             | 0              | 0–28                                                                                 |
| `radius`                             | 18             | 0–48                                                                                 |
| `border`                             | 1              | 0–6                                                                                  |
| `title_height`                       | 44             | 32–80                                                                                |
| `sidebar_width`                      | 232            | 180–340                                                                              |
| `nav_height`                         | 38             | 28–56                                                                                |
| `nav_radius`                         | 9              | 0–48                                                                                 |
| `card_radius`                        | 18             | 0–32                                                                                 |
| `card_padding`                       | 18             | 4–28                                                                                 |

Other presets save their own values. A manually supplied partial
`[studio.frame]` table defaults its missing title height and sidebar width
to 46 and 252. The remaining defaults match the table above.
`inset` pads the contents inside the painted window frame, rather than adding
transparent space outside it. Dialog overlays are clipped to that frame too.

## What's configurable

Grouped by Studio page. Keys are config paths (`table.key`).

### Look & feel

| Page       | Settings                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Themes     | **looks** — six one-click looks and _Restore my look_ (`looks.*`, see [Looks](#looks)); light / dark / automatic and its schedule, matching the desktop's light/dark preference both ways (`theme.*`, `theme.sync_system`), palette tuning (`theme.adjustments`), theme crossfade (`theme.transition_ms`), icons (`appearance.*`), corner roundness, shadows, borders, backdrop dim; under **Components**, the **slider design** of the thick volume, brightness and mixer sliders (`style.slider_design` = `classic`, the default: the fill, a small gap, an upright handle in the accent, another gap and the rest of the track ending in a stop dot, with Material Expressive corners (a wide cap away from the handle, a soft edge facing it) and a handle standing proud of the track; `continuous`: one track with a short grip inside the fill's end; `pill`: a round knob on the fill's end that stretches into a pill while held; `wavy`: the classic layout with a gentle wave along the fill that flows only while you drag; `segmented`: ten rounded steps that fill in turn; thin sliders always keep the classic look); the other **component designs**, each `classic` by default: `style.button_design` (`classic`, `square`, `expressive`, `cut`, `elevated`), `style.toggle_design` (`classic`, `material`, `expressive`, `round`), `style.input_design` (`classic`, `filled`, `outlined`, `pill`), `style.chip_design` (`classic`, `material`, `connected`), `style.surface_corners` (`rounded`, `asymmetric`, `square`, `squircle`, `cut`; `style.radius_scale` still sets the size; squircle and cut cards clip their contents to the rounded rectangle inside their shape) and `style.card_style` (`tonal`, `raised` — no shadow while `style.shadows` is off —, `outlined`); the Components **presets** write these and `style.slider_design` together (`looks.keep_components`: picking a look keeps your designs instead of applying the look's); and the **slider handle** (`style.slider_handle` = `line`: the upright handle between a slider's fill and its track, with a small gap on each side and a stop dot at the track's end, or the grip of the continuous design; `none`: the fill's rounded end alone; the pill and segmented designs ignore it) (`style.*`); the theme; **other apps** — the app theming switches, all off by default (`integrations.*`, see [App theming](#app-theming-integrations)); **cursor** (the opt-in `cursors` plugin) — theme, size, hide while typing / when idle, Hyprland's software cursor and hide on touch (`compositor.input.cursor.theme`, `.size`, `.hide_when_typing`, `.hide_after_secs`, `.no_hardware_cursors`, `.hide_on_touch`; themes Mandara downloaded are listed in `~/.local/share/mandara/cursor-themes.json`) |
| Wallpaper  | folder, picker style / size / focus / names, fill and colour, transitions, random transition each change (`wallpaper.random_transition`), crossfade (`wallpaper.crossfade_ms`), light / dark and per-display variants, colors from the wallpaper (`wallpaper.match_colors`, `wallpaper.remember_colors`, and the remembered per-wallpaper `wallpaper.color_choices`), (`wallpaper.*`); video wallpapers: pause behind windows / on battery, frame-rate limit, first frame only (`wallpaper.video.*`, see [Video wallpapers](#video-wallpapers)); the slideshow (`wallpaper.slideshow.*`, see [Wallpaper slideshow](#wallpaper-slideshow))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Desktop    | clocks (including classic and analog), weather, world clock, countdown, calendars, profile, toggles, sliders, five media layouts, machine card, system stats, screen time, at a glance, GitHub, exchange rates, AI usage, per-widget plate shape, outline, shadow, header, frame, rotation and mirror, alignment, font, numerals, calendar and language, show / hide them all (`desktop.widgets.*`, see [Desktop widgets](#desktop-widgets)); desktop cards (`cards.*`); the right-click menu: ring or list, items and their order, custom programs, size, labels, gesture, glass and animation (`desktop.menu.*`, see [Desktop menu](#desktop-menu))                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Typography | interface / display / monospace fonts, text scale, weight and letter roundness (`typography.*`); opt-in **system font sync** (`typography.sync.enabled` plus `fontconfig` / `gtk` / `qt` / `kde` / `browsers`) pushes those families to the desktop and restores Mandara's writes when turned off                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Motion     | stiffness, damping, mass, animation speed, Material motion scheme (Expressive or Standard), reduce motion (`motion.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |

### Desktop

| Page               | Settings                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Bars               | **Bar**: layout and appearance (`bar.*`); **Sidebars**: what each side edge holds, then the left/right plugin bars (`side_bars.*`) and the sidebar panel's widget tabs, cards and appearance (`sidebar.*`, `sidebar.look.*`); **Drop-down panels**: geometry, material, main menu and animation (`panels.*`, `bar.panel_radius`); **Edges & corners**: hover triggers (`edges.*`, `sidebar.hover_reveal`), hot corners (`hot_corners.*`) and rounded screen corners (`screen_corners.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Dock               | layout (position, size — default 56 px, magnification, `dock.spring_feel` = `crisp` / `fluid` / `taut` / `off`), behaviour (auto-hide, delays, slide speed, bounces, `dock.click_behavior` = `focus-cycle` / `minimize-restore`, minimize into icon; window geometry is checked periodically only for Smart hiding), apps (`pinned` order — `"@launcher"` is the launcher button, at any position; it replaces 0.22's `launcher_button` / `launcher_at_end`, which are moved into `pinned` once — running, recent apps, indicators, badges), stacks (`[[dock.stacks]]` path / view / sort / display, `stack_items`, `fan_items`, `stack_names`), the Applications folder (`[dock.applications]` enabled / view / order / icon_size; replaces 0.1's `applications_slot`), Trash, the now-playing chip (`dock.media_chip`), appearance (freestanding icons, `dock.auto_squircle`, opacity, tint, radius, padding, spacing, shadow, rim; `dock.material` = `classic`, the default, or `liquid`, with `dock.gloss` and `dock.refraction`, 0–1; grain under `[dock.grain]`, see [Surface grain](#surface-grain); `dock.separator_style` = `line` or `space`), indicators (`dock.indicator` = `dots`, `dot`, `bar`, `glow` or `none`), name labels (`dock.tooltip_style` = `pill` or `material`, `dock.tooltip_delay_ms`, 0–1000, 0 by default), the hover lift (`dock.hover_lift`, 0–16 px, with `[dock.motion] hover`) — every number clamped to `mandara_config::dock::ranges` (`dock.*`) |
| Launcher           | ready-made looks ([Launcher looks](#launcher-looks)), style (classic / beacon / poster), placement (`launcher.look.position`, see [Launcher placement](#launcher-placement)), align to the launcher button, width / height when attached and in the center, layout, grid columns and icon size, category chips, grouped results, keyboard hints, Beacon bar width and height, dim, results (`launcher.max_results`), providers and prefixes, ranking half-life and recent count, launching (`launcher.launch.*`, including `running_apps = "focus"` or `"launch"`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Window switcher    | style, previews, scope, thumbnail width, columns (`switcher.*`); screen time retention, idle and limits (`screen_time.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Notifications      | position, width, scale, opacity, joined to the bar (`notifications.joined`, off by default), timeouts per urgency, maximum visible, history size and age, do not disturb, quiet hours, rules (`notifications.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| On-screen displays | kinds, hold time, scale, opacity, offsets (`osd.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

### System

| Page                  | Settings                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Displays              | per-display shell surfaces, external-monitor and software brightness (`displays.brightness.*`, `displays.soft_brightness.enabled` — overlay dimming below the hardware floor, off by default; the quick-settings slider marks that range), night light (`displays.*`, `night_light.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Audio & media         | volume step, over-amplification, devices, routes (`audio.*`), players (`media.*`), sounds (`sounds.*`); visualizer and lyrics (Media plugin). Sound and sidebar device pickers share the labels and hidden-device choices configured here: click the current output or microphone name to choose a device                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Network & Bluetooth   | `network.*`, `bluetooth.*`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Power & idle          | idle stages per power source, lock grace, battery alert levels (`power.low_percent`, `power.critical_percent`, `power.peripheral_low_percent` — also the coral mark of the battery OSD and the Bluetooth device rings), power profiles, session menu (its entries, the edge dock, grid, cards or poster style — `session_menu.style` = `dock`, `grid`, `cards` or `poster`, the cards lined up by `session_menu.cards_layout` = `row`, the default, or `column`, both centred and wrapping when they don't fit —; the poster is one centred card of separated pill buttons, Lock, Sleep and Log out tonal up top, Restart and Shut down under their own eyebrow, the rest outlined below, with `session_menu.show_battery` ending its detail line with the battery reading —, and where the dock opens: `session_menu.position` = `side`, the default, opposite the sidebar; `left`; `right`; `top`; `bottom`. At the bar, the menu joins an edge-frame bar or opens as a card beside a floating bar; away from the bar, it opens from the screen edge. Around the Notch bar, the background dim follows its rounded ends and shoulders, keeping the bar bright without leaving bright wallpaper at the screen corners. A bottom dock keeps it in a card above the dock), hooks (`idle.*`, `power.*`, `session_menu.*`, `hooks.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Date, time & location | formats, the clock panel's calendar (week numbers, `weekend` days), calendars (refresh, reminders, agenda days), location, weather refresh (`datetime.*`, `calendar.*`, `location.*`, `weather.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Applications          | default and preferred apps, autostart (`apps.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Compositor            | only the compositors installed here get a tab (with a single desktop the selector is gone), the generated drop-in (`compositor.manage`), window look and effects, rules, tags and layouts (`compositor.*`), the palette's colours on the compositor (`integrations.compositor_borders`: on Umbriel its whole `[colors]`, `[colors.border]`, `[colors.overview]`, `[colors.tab_bar]` and `[colors.title_bar]` scheme, elsewhere the border roles), Umbriel's own detail in the same two cards (`compositor.umbriel.*`): under **Window look**, `outer_border_width`, `drag_opacity`, `opaque_fullscreen`, `prefer_no_csd`; under **Effects**, `blur_radius`, `blur_passes`, `blur_noise`, `blur_brightness`, `blur_contrast`, `blur_saturation`, `blur_optimized`, `shadow_softness`, `shadow_x`, `shadow_y`, `shell_blur`, `shell_blur_popups`, `shell_blur_ignore_alpha`, `shell_live_blur` (the last four give Mandara's own bar, panels, dock and notifications the blur behind them, and `shell_live_blur` blurs the live content rather than the cached wallpaper); the window-rule builder matches on `app_id`, `title`, `layout` and `output` (regular expressions) and, on Umbriel, on scratchpad windows, dialogs and windows maximized to edges (`compositor.window_rules.*`), and sets `default_maximize`, `border_width` and `corner_radius` per rule there; on MangoWM, which overview the shell opens (`compositor.mango_overview.style` = `classic`, the default packed-card overview, or a MangoWM 0.19+ workspace overview: `workspace-all`, `workspace-occupied`, `workspace-scroll-all`, `workspace-scroll-occupied`) and optional workspace-overview visuals (`gap`, `scroll_direction`, `focused_dim_opacity`, `unfocused_dim_opacity` — written only when set); the Config doctor's start-up notification about new problems in your compositor config (`compositor.doctor_notify`, on by default) |

### Security & accounts

| Page                         | Settings                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ---------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Login & Lock Screens → Login | the greeter's own designer (look, timings, backgrounds)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Login & Lock Screens → Lock  | **design** (`lock.design`: `mandara`, `midnight-card`, `material-you`, `ghostline`, `chrome-halo` or `meridian`), clock (`lock.clock_style`, `lock.clock_scale`, `lock.clock_color`), background (`lock.background`, `lock.blur`, `lock.dim`, `lock.vignette`), password input (`lock.field_style`, `lock.field_width`, `lock.prompt_text`), **password symbols** (`lock.password_symbols`: `shapes-to-dots`, `shapes`, or `dots`; `lock.password_shape_ms` hold time), avatar & greeting (`lock.show_avatar`, `lock.avatar_shape`, `lock.greeting`), what it shows, OLED care, **low-battery mark** (`lock.low_battery_percent`) |
| Privacy                      | indicators, ignored apps, camera poll (`privacy.*`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| General → Security           | polkit agent, keyring prompter, **password dialog width** (`general.auth_dialog_width`, 360–640 px, both the polkit and keyring-unlock dialogs)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |

### Extend — plugin settings

Each plugin's modal also lists the shell settings it drives. New in this
pass are the refresh intervals, list lengths and thresholds that used to be
fixed:

| Plugin                                      | Keys (`plugins.settings.<id>.…`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Default                                                                                                                                                      |
| ------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Resources (`resources`)                     | `refresh_ms` (also the bar rings), `disks_every_s`, `top_apps`, `disk_warn_percent`, `disk_full_percent`, `bar_style` (`rings`, `icon`, `numbers`, `sparkline`, `chart`), `bar_metrics` (`both`, `cpu`, `memory`), `bar_refresh_ms` (the Numbers, Sparkline and Chart chips while the bar shows them, 500–10000 ms)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | 1500 ms, 15 s, 5, 80 %, 90 %, rings, both, 1000 ms                                                                                                        |
| Fetch (`fetch`)                             | `refresh_s` (how often the machine and system figures are re-read while the poster window is open, 2–60 s)                                                                                                                                                                                                                                                                                                                                                                                                                          | 2 s                                                                                                                                                            |
| Process hunter (`processes`)                | `refresh_ms`, `hot_cpu_percent`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | 1500 ms, 50 %                                                                                                                                                |
| Containers (`containers`)                   | `hot_cpu_percent`, `refresh_s` (list refresh while the panel is closed, 5–600 s) (plus engine, stopped containers, log lines)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | 80 %, 30 s                                                                                                                                                   |
| Updates (`updates`)                         | `first_check_delay_s` (0–600 s after login), `news_count` (Arch news headlines, 1–5), `run_in` (`mandara`: in the panel with progress, or `terminal`), `nixos_keep` (generations a NixOS clean-up keeps, 1–30)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | 20 s, 1, `mandara`, 5                                                                                                                                        |
| Media (`media`)                             | `lyrics_rows` (odd, 3–9), `bar_title` (the track's title inside the bar pill), `hide_when_paused` (the bar item only while something plays), `pill_wave_smoothing` (0–0.95, how calmly the bar and dock pill wave follows the music), `bar_pill_stretch` (0–1.5, how long the bar pill stretches between the art and the transport)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | 5, off, off, 0.8, 0.9                                                                                                                                                   |
| Workspaces (`workspaces`)                   | `labels` (`auto`: the number or a name of up to two characters, `number`, `dots`), `app_icons` (the apps' icons on each pill), `hide_empty` (only tags / workspaces with windows, plus the active and urgent ones)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | auto, on, off                                                                                                                                                |
| Active window (`active-window`)             | `show` (`app-and-title`, `app`, `title`), `max_width` (120–720 px)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | app and title, 420 px                                                                                                                                        |
| Audio (`audio`)                             | `bar_level` (the volume beside the speaker icon)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | on                                                                                                                                                           |
| Power (`power`)                             | `bar_percent` (the charge beside the battery icon), `hide_when_charged` (no battery in the bar while it is plugged in and not charging: full, or held at a charge limit)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | on, off                                                                                                                                                      |
| Screenshot (`screenshot`)                   | `toolbar_position` (`top`, `bottom`; the toolbar's arrow button or M flips it live), `toolbar_scale` (0.75–1.5 ×, also its hint strip), `escape` (`close`: Esc closes snipping, or `toolbar`: keep the idle toolbar), `countdown` ("Capture in N s" and `--delay` without a number, 1–10 s)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | top, 1 ×, close, 3 s                                                                                                                                         |
| Screen recorder (`screenshot`, `record_*`)  | `record_backend` (`auto`, `gpu-screen-recorder`, `wf-recorder`, `builtin`), `record_source` (`screen`, `region`, `window`: what `record start` and shortcuts take), `record_monitor` (an output name; empty = the focused display), `record_resolution` (`native`, `1080p`, `1440p`, `4k`: a limit, never upscaled), `record_fps` (24, 30, 60, 90, 120), `record_codec` (`h264`, `hevc`, `av1`), `record_quality` (`low`, `medium`, `high`, `custom`), `record_bitrate` (custom quality, 1000–150000 kbit/s), `record_container` (`mp4`, `mkv`, `webm`), `record_width` (the built-in encoder's width limit, 640–3840 px), `record_audio` (`none`, `system`, `mic`, `both`), `record_audio_output` / `record_audio_input` (device names; empty = the default), `record_countdown` (0, 3, 5, 10 s), `record_indicator` (`pill`: a small floating pill with the time, pause and stop; `bar`: the Screenshot chip comes out in the bar until the recording ends; `off`: nothing on screen), `record_pill_corner` (`top-left`, `top-right`, `bottom-left`, `bottom-right`: the corner the floating pill snaps to; drag the pill to another corner to change it), `record_directory`, `record_filename` (strftime), `record_open_folder` | auto, screen, focused, native, 30, H.264, high, 12000, MP4, 1600 px, none, default, 0 s, pill, top-right, Videos/Recordings, `Recording_%Y-%m-%d_%H-%M-%S`, off         |
| Clipboard (`[clipboard]`)                   | `pinned_shown` (pinned rows above the history, 0–12), `preview_lines` (lines of code, CSS and Markdown per row, 0–8), `kind_chips` (filter chips by kind), `max_collected` (entries kept in collections)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | 4, 3, on, 500                                                                                                                                                |
| Services (`services`)                       | `list_refresh_s`, `failed_check_s` (plus default view, alert, journal lines)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | 4 s, 60 s                                                                                                                                                    |
| Drives (`drives`)                           | `usage_every_s`, `full_warn_percent`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | 10 s, 90 %                                                                                                                                                   |
| Network speed (`net-speed`)                 | `interval_s`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | 1 s                                                                                                                                                          |
| Network (`network`)                         | `networks_shown`, `vpns_shown`, `bar_style` (`icon`, `name`, `signal`, `both`), `bar_width` (room for the name, 60–240 px)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | 7, 4, icon, 120 px                                                                                                                                           |
| Clock (`clock`)                             | `agenda_rows`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | 5                                                                                                                                                            |
| To-do (`todo`)                              | `panel_rows`, `card_rows`, `default_list` (list name; empty: Inbox), `show_completed`, `sort` (`newest`, `oldest`, `alphabetical`), `bar_count` (empty: all lists, or a list name)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | 14, 8, Inbox, on, newest, all                                                                                                                                |
| Notes (`notes`)                             | `default_topic` (empty: Notes), `storage_folder` (empty: `~/.local/share/mandara/notes`), `preview_by_default`, `editor_font` (`sans`, `mono`), `editor_size`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | Notes, data folder, on, sans, 13 px                                                                                                                          |
| Bluetooth (`bluetooth`)                     | `battery_warn_percent` (coral follows Power → peripheral alerts), `bar_style` (`icon`, `name`, `battery`), `bar_width` (room for the device's name, 60–240 px)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | 30 %, icon, 120 px                                                                                                                                           |
| Notifications (`notifications`)             | `bar_style` (`icon`: the bell and badge, `latest`: the latest notification and the count), `bar_width` (room for its text, 80–360 px), `hide_when_empty` (no bell in the bar while there is nothing to show; the moon of Do not disturb keeps it)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | icon, 180 px, off                                                                                                                                            |
| Authenticator (`authenticator`)             | `visible_rows`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | 6                                                                                                                                                            |
| Wallpaper generator (`wallpaper-generator`) | recipe, size, format, folder, schedule and video loops: see [Wallpaper generator](#wallpaper-generator)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |                                                                                                                                                              |
| Wallhaven (`wallhaven`, opt-in)             | `wallpaper.wallhaven_query` (default search; empty: the toplist), `wallpaper.wallhaven_sorting` (`toplist`, `date_added`, `views`, `favorites`, `random`) — shown on Studio → Wallpaper while the plugin is on; off, no Wallhaven request is made                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | empty, toplist                                                                                                                                               |
| Cursor themes (`cursors`, opt-in)           | `compositor.input.cursor.*` — written to the compositor drop-in, `~/.icons/default` and applied live only while the plugin is on                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | unset                                                                                                                                                        |
| Sound themes (`sound-themes`, opt-in)       | `sounds.theme` (the theme Mandara's own sounds play from, set by Apply; used whether or not the plugin is on), `sounds.desktop_sync` (Apply to apps: GTK's `org.gnome.desktop.sound`, existing `settings.ini` files and `kdeglobals`, only while the plugin is on); the event switches `sounds.lock`, `devices`, `trash`, `brightness_change`, `complete` and `sounds.quiet_in_dnd`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | your desktop's, on; on, on, on, off, on; on                                                                                                                  |
| Task progress (`progress`, opt-in)          | `notify` (a notification when a task is done or fails), `show_when_idle` (a quiet ring in the bar when nothing is running)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | on, off                                                                                                                                                      |
| Eye breaks (`breaks`, opt-in)               | `every_min` (active minutes between short breaks), `short_s`, `long_every_min` (0: no long breaks), `long_min`, `style` (`notification`, `overlay`), `skip_fullscreen`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | 20 min, 20 s, 60 min, 5 min, notification, on                                                                                                                |
| Presentation mode (`presentation`, opt-in)  | `auto_screen_share` (on while an app shares the screen)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | off                                                                                                                                                          |
| Share to phone (`share`, opt-in)            | `minutes` (the link stops after this long, 1–120), `once` (stop after the first download)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | 10 min, on                                                                                                                                                   |
| Uptime monitor (`uptime`, opt-in)           | `checks` (`https://…`, `http://…` or `host:port`, optionally `Name=target`, comma-separated), `interval_s` (10–3600), `notify`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | empty, 60 s, on                                                                                                                                              |
| Local AI (`local-ai`, opt-in)               | `provider`, `server`, `model`, `use_api_key`, `reply_tokens`, `context_bytes`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | Ollama, provider's local address, no model selected, no optional key, 1024 tokens, 16384 bytes; an existing Ollama `url` is preserved ([guide](local-ai.md)) |
| Git repositories (`git-repos`, opt-in)      | `roots` (folders to look in, comma-separated), `depth` (1–6)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | `~/projects, ~/Projects, ~/code, ~/src, ~/dev, ~/git`, 3                                                                                                     |
| CI status (`ci`, opt-in)                    | `repos` (`owner/name`, comma-separated), `use_gh_token` (the `gh` CLI's login for private repos and higher limits; else `GITHUB_TOKEN`), `notify`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | empty, on, on                                                                                                                                                |
| Crash reports (`crashes`, opt-in)           | `notify` (a notification for a new crash)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | on                                                                                                                                                           |

| Bubble chat (`bubble`, opt-in)              | `position` (top / middle / bottom × left / center / right), `margin` (0–240 px), `max_width` (180–1400 px), `max_bubbles` (1–20), `opacity` (0.1–1), `corner_radius` (0–40 px), `display_seconds` (0.5–30), `font_size` (8–48 px), `font_weight` (100–1000, Google Sans Flex's weight axis), `italic`, `line_height` (1–2), `width` (wdth, 25–151), `optical_size` (opsz, 1–144), `grade` (GRAD), `roundness` (ROND, 0–100), `slant` (slnt, degrees), `tabular_numbers`, `slashed_zero`, `stylistic_set` (`off`, `ss01`, `ss02`, `ss09`), `ligatures`, `features` (more OpenType tags: `frac`, `sups`, `subs`, `ordn`, `dlig`, `pnum`, `lnum`…, a leading `-` or `=0` turns one off) | bottom right, 32 px, 560 px, 8, 0.94, 18 px, 4 s, 17 px, 420, off, 1.35, 100, 18, 0, 0, 0, off, off, off, on, empty |
| Keystroke visualizer (`keystroke`, opt-in)  | `position` (top / middle / bottom × left / center / right), `margin` (0–240 px), `opacity` (0.1–1), `corner_radius` (0–40 px), `display_seconds` (0.5–30), `key_size` (16–72 px, the cap height), `font_weight` (100–1000, Google Sans Flex's weight axis), `italic`, `width` (wdth, 25–151), `optical_size` (opsz, 1–144), `grade` (GRAD), `roundness` (ROND, 0–100), `slant` (slnt, degrees), `tabular_numbers`, `slashed_zero`, `stylistic_set` (`off`, `ss01`, `ss02`, `ss09`), `ligatures`, `features` (more OpenType tags: `frac`, `sups`, `subs`, `ordn`, `dlig`, `pnum`, `lnum`…, a leading `-` or `=0` turns one off), `max_keys` (1–50 caps kept), `max_combo_keys` (2–12 keys in one combined cap), `max_word_length` (1–50), `separate_duplicate_keys`, `combine_modifier_keys`, `unify_words` | bottom center, 32 px, 0.94, 9 px, 2 s, 30 px, 500, off, 100, 18, 0, 0, 0, off, off, off, on, empty, 5, 4, 20, on, off, off |

Older plugin settings (weather, pomodoro, screenshot and
recording, updates, world clock, power history, media lyrics, visualizer,
tray, drives, containers, services) are unchanged.

### Covered by a global setting

Some values deliberately have no knob of their own because a global one
already scales them:

| Values                                  | Covered by                                                                 |
| --------------------------------------- | -------------------------------------------------------------------------- |
| per-element corner radii                | Themes → Corner roundness (`style.radius_scale`), bar / panel / card radii |
| panel and card spacing, padding, widths | `panels.width_scale`, `panels.padding`, `sidebar.look.*`                   |
| text and icon sizes                     | `typography.scale`, `bar.text_scale`, `bar.icon_scale`                     |
| animation durations and springs         | `motion.*` (speed, reduce motion), panel / sidebar spring overrides        |
| colours, glows and alphas               | the theme's tokens, `*.opacity`, `bar.tint`, `style.backdrop_dim`          |
| the plugins' quick toasts               | `panels.toast_ms` (they stay 65 % as long)                                 |

## Guard

`crates/mandara-ui/tests/no_hardcoded.rs` scans the shell, Studio, greeter
and service sources (tests, comments, strings and `const` items stripped)
for bare `px(<number>)`, `Duration::from_millis(<number>)` and
`Duration::from_secs(<number>)`. The few files that still have such
literals (fixed dialog and Studio geometry) are listed with a reason and an
exact count in `crates/mandara-ui/tests/literal_allowlist.tsv`. A new literal
fails the test. Make it a setting, or a named constant whose comment says
why it is fixed. Studio's settings audit (`settings_audit.rs`) separately
checks that every Studio control has code that reads it and every plugin
setting the shell reads has a control.

### Adding a setting

1. A config field (or a plugin key) with its default = today's value, and a
   named range (`mandara_config::surfaces::ranges`, or a `*_RANGE` constant
   next to the plugin's default).
2. Read it from the config snapshot where it's used, clamped to the range.
   No restart, no per-frame allocation.
3. A registry entry (`crates/mandara-studio/src/registry*.rs`) on the right
   page. Plugin keys go in the plugin's group so they appear in its modal.
4. Translate the label and help (`MANDARA_I18N_DUMP=1 cargo test -p
   mandara-i18n`, then the twenty catalogs in `crates/mandara-i18n/locales`).

Built-in code can borrow text with `PluginsConfig::setting_str`, or use
`setting_or_else` when constructing a typed fallback is expensive. The latter
only runs its closure for a missing or invalid value. `setting` keeps its
existing eager-default behavior. Resolve a view's settings once per immutable
`ConfigStore::snapshot()` where possible, and refresh them when that snapshot
changes rather than cloning TOML values during every frame.

## KWin integration

On Plasma Wayland, Mandara’s native KWin driver reads workspaces, windows
and outputs through Plasma protocols. KWin settings stay in Plasma System
Settings. Studio locks the compositor settings it cannot apply and explains
why. Autostart uses Mandara’s own XDG desktop entry. See
[Plasma / KWin](install.md#plasma--kwin) for setup and supported controls.

## Aqueous integration

In an Aqueous session, Mandara's native driver follows workspaces, windows
and outputs over the IPC socket Aqueous exports as `AQUEOUS_SOCKET`.
Aqueous's settings stay in its own files in `~/.config/aqueous`. Mandara
writes no drop-in or include line there. Studio locks the compositor
settings it cannot apply and explains why. See [Aqueous](install.md#aqueous)
for setup and what the bar can control.

## labwc and COSMIC integration

labwc and COSMIC have no IPC socket. Mandara follows their workspaces with
the standard `ext-workspace-v1` Wayland protocol. It follows their windows
with the wlr foreign-toplevel protocol (labwc) or
`ext-foreign-toplevel-list-v1` plus COSMIC's toplevel protocols (COSMIC).

labwc keeps its settings in `~/.config/labwc` (`rc.xml`, `autostart`).
COSMIC keeps its settings in COSMIC Settings. Mandara writes no drop-in or
include line for either. Studio locks the compositor settings it cannot
apply and explains why. See
## Jay and Pinnacle integration

Jay is followed over `ext-workspace-v1` and the wlr foreign-toplevel
protocol on one background connection. Pinnacle is followed over its gRPC
socket on one background connection, including its outputs, tags, windows
and shortcuts. Both keep their settings in their own files or config
programs, so Mandara writes no drop-in or include line for them and Studio
locks the compositor settings it cannot apply and explains why. See
[Jay](install.md#jay) and [Pinnacle](install.md#pinnacle) for setup and what
the bar can control.

[labwc](install.md#labwc) and [COSMIC](install.md#cosmic) for setup and what
the bar can control.

## Desktop widgets

`[desktop.widgets]` lists everything painted on the wallpaper layer
besides the image (model: `crates/mandara-config/src/desktop_widgets.rs`).
The list is empty by default. An empty list costs nothing. There is no
plane, no timer and no sampler. Each `[[desktop.widgets.items]]` is one
widget. Its `kind` picks the variant. The variant's keys sit beside the
common ones.

`desktop.widgets.hidden = true` hides every widget at once. That includes
the classic clock and the cards. It does so without switching any off (the
desktop menu's _Hide desktop widgets_,
`mandara msg desktop widgets hide|show|toggle`). Desktop edit mode shows
them anyway.

Older configs with `face = "word"`, `"split-flap"`, `"nixie"` or
`"binary"` now read as `headline` (stacked digits). Date widgets accept
`layout = "ticket"` or `"perpetual"`. Weather accepts
`"ribbon"`, `"thermometer"` or
`"humidity-rose"`. They use the existing appearance and placement fields. A config that still names a removed kind or layout falls back to a surviving default.

Authentication screens have separate, empty collections. `[lock.widgets]`
is in the shell config. `[widgets]` is in `greeter.toml`. Their `items` use
this same schema, with a maximum of 24 eligible passive widgets. `units`
is `metric` or `imperial`. Optional `weather` contains public `latitude`,
`longitude` and `place`. Invalid coordinates are discarded. Account feeds,
calendar events, private countdown details, interactive cards and actions
are excluded. Text decorations keep their custom text when copied. That
text remains public on the login or lock screen. See the
[login/lock editor](lock-and-login.md#widgets-on-login-and-lock-screens).

| Key                                                   | Meaning                                                                                                                                                                                                                                                                                                                                          |
| ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `id`, `enabled`                                       | stable id (`clock-2`), on / off                                                                                                                                                                                                                                                                                                                  |
| `place.displays`                                      | connector names it shows on; empty = every display                                                                                                                                                                                                                                                                                               |
| `place.anchor`                                        | `top-left` … `bottom-right`, `center`: the display point and the widget point pinned together                                                                                                                                                                                                                                                    |
| `place.x`, `place.y`                                  | offset from the anchor, fractions of the display (−1 … 1)                                                                                                                                                                                                                                                                                        |
| `place.scale`                                         | 1 = designed size on a 1080 px tall display (0.25 … 4)                                                                                                                                                                                                                                                                                           |
| `place.opacity`                                       | 0 … 1                                                                                                                                                                                                                                                                                                                                            |
| `place.rotation`, `place.flip_x`, `place.flip_y`      | turn the painted widget (−180 … 180 degrees) and mirror it; interactive cards stay upright                                                                                                                                                                                                                                                       |
| `look.tone`, `look.accent`                            | `auto` (light or dark against the wallpaper under it), `on-surface`, `accent`, `custom` with `look.custom_color` / `custom_accent` (`#rrggbb` or `oklch(L C H)`)                                                                                                                                                                                 |
| `look.font`                                           | `widgets` (Typography → Desktop widgets, `typography.widgets_font`; the display face when that is empty), `display`, `ui`, `mono`, or `custom` with `look.font_family`                                                                                                                                                                 |
| `look.effect`, `look.effect_strength`                 | `none`, `shadow`, `glow`; strength 0.1 … 2 (1 = as designed)                                                                                                                                                                                                                                                                                     |
| `look.align`                                          | `auto` (with the anchor; decorations centre), `start`, `center`, `end`                                                                                                                                                                                                                                                                           |
| `look.plate`                                          | `none`, `glass` (theme surface at `look.plate_opacity`, 0.05 … 1, with a specular rim) or `solid`; `look.plate_radius` (0 … 64) and `look.plate_padding` (0 … 96), reference px. On a plate, `auto` colours read against the plate.                                                                                                              |
| `look.plate_shape`                                    | `rect` (corners from `plate_radius`), `circle`, `squircle`, `cookie` and `flower` (`plate_lobes` 3 … 24, `plate_depth` 0.02 … 0.3), `pentagon`, `chamfer` (`plate_chamfer` 0 … 64), `stadium` (a capsule with fully rounded ends), `skew` (`plate_skew` −30 … 30 degrees), `deckle` (torn paper). The same shapes serve check boxes, cells, covers and markers where a kind has a shape option. |
| `look.outline_width`, `outline_tone`, `outline_color` | an outline round the plate (0 … 12 reference px), `auto` / `on-surface` / `accent` / `custom`                                                                                                                                                                                                                                                    |
| `look.shadow`                                         | `none`, `soft` or `hard` (a solid offset copy, the sticker look); `shadow_x`, `shadow_y` (−40 … 40), `shadow_blur` (0 … 60), `shadow_opacity` (0 … 1), `shadow_tone` / `shadow_color`                                                                                                                                                            |
| `look.header`, `header_size`, `header_rule`           | a title line over the widget, its size and a rule under it                                                                                                                                                                                                                                                                                       |
| `look.chrome`                                         | `none`, `window` (a classic title bar with the header in it), `tape` (washi tape across the top, `tape_angle` 0 … 60) or `polaroid` (a white border with a deeper bottom); `chrome_tone` / `chrome_color`                                                                                                                                        |
| `locale.numerals`                                     | `auto` or `western` (Western digits in every language)                                                                                                                                                                                                                                                                     |
| `locale.calendar`                                     | `gregorian` or `none` (clocks and the countdown)                                                                                                                                                                                                          |
| `locale.language`                                     | a language code for names and words (`ar`, `de`, …; empty = the interface's); it also sets the reading direction                                                                                                                                                                                                                                 |

The stacked headline shows no date, so Studio locks its calendar control
with an explanation.

`[desktop.widgets] version` records the defaults a list was written for. A
list from before version 1 (no numerals, calendar or widgets font yet) is
upgraded once (Western digits, the display face through `widgets`). Every kind comes from a first-party plugin
(`desktop-clocks`, `desktop-now-playing`, `desktop-calendar`,
`desktop-weather`, `desktop-world-clock`, `desktop-countdown`,
`desktop-identity`, `desktop-info`, and the to-do plugin
for its card). A widget whose plugin is off isn't drawn.

Kinds:

- **`clock`** — `face`: `headline`, `ring`,
  `minimal`, `analog`, or the classic clock's own
  `classic` (with its glow, date pill and audio
  ring; the first enabled one is drawn). `seconds` (analog,
  classic and the stacked headline: only that small plane redraws each second, and only while the
  desktop is visible), `date`, `weather` (needs the weather plugin and a
  location), `audio_ring` (classic face), `ring_progress` = `hour` / `day`
  (the ring face's wavy progress, and the minimal clock's percent),
  `percent` (minimal: how much of the hour or day has passed, under the
  time), `dial_numbers` (analog). Other clocks redraw once a minute. The
  `ring` clock is a tonal disc: a thick wavy progress line round the
  hero time inside it, with the date under the disc when `date` is on.
  The `minimal` clock is a simple tonal pill: the date over a huge
  time, with that percent under it as a small accent line. Its plate
  is a stadium by default, sized by the stack inside it, and the usual
  plate settings shape it. Turn `percent` off for just the date and
  the time. The
  `headline` face (Stacked digits in Studio) is two rows of giant bare
  digits: the hours over the minutes with no colon and no date, each
  digit tucked into the next so the rows interlock, in two tones.
  Its small top-corner mark is the live seconds when `seconds` is on,
  or AM/PM on a 12-hour clock. Both stacked faces interlock with a
  cut: the front tone's digits knock the back tone's out along their
  contour, so the wallpaper shows through the channel between them.
  `face_options.rounded` (0–100, default 60) rounds the digits'
  corners through the typeface's roundness axis; a face without that
  axis keeps its own corners.
  More faces: `shape` (the time centred in the filled
  `face_options.shape`, shrunk to fit inside it),
  `dot-matrix` (the time as round dots on its plate, with the date under
  it), `boxes` (a digit in each connected tile, with AM / PM chips),
  `hud` (`slant`, `moon`, the part of
  the day), and `numerals` (hands over giant numerals). A clock
  saved with the removed `pixel` face loads as `dot-matrix`, and one
  saved with the removed `orbit` face loads as the analog dial. The
  analog dial takes `analog = { dial, dial_fill, marks (none / dots /
  ticks / numbers), hour_hand (classic / fill / hollow), hand_width,
  seconds_style (hand / dot), date_style (under / bubble / box / pill),
  dial_turn, two_tone_hands }` (the `pill` date style writes the date and,
  when weather is on and known, the weather in pills under the dial).
- **`date`** — `layout` (`month`, `week`, `agenda`, `tile`), `marker`
  (today's shape), `week_numbers`, `event_dots`, `rows` (agenda). Events
  come from `[calendar]`.
- **`weather`** also takes `layout` = `sentence` (`sentences`: your own
  lines per condition), `disc` (`disc` size, `dotted_ring`) and `hourly`
  (`hours`, `fill`).
- **`profile`**, **`toggles`**, **`sliders`** (`desktop-identity`) —
  profile: `avatar` (a shape), `login`, `uptime`, `show_status`.
  Toggles: `toggles` (`wifi`, `bluetooth`, `dnd`,
  `night-light`, …), `shape_off`, `shape_on` (the tile morphs), `columns`,
  `labels`. Sliders: `levels` (`volume`, `brightness`), `vertical`,
  `length`, `thickness`; click or scroll to set.
- **`media`** — `layout` (`vinyl`, `device`, `shaped`, `side-pill`,
  `lyrics`), `size` (the cover's size; the player card's
  height), `spin` and `grooves` (kept for old configs; the player card
  no longer turns), `shapes` (the shaped cover's shapes), `lines` (lyrics), `controls`. Only while a
  player is loaded.
- **`fetch`**, **`stats`**, **`screen-time`**, **`glance`**, **`github`**,
  **`currency`**, **`ai-usage`**
  (`desktop-info`) — the machine card (`layout` = `terminal`, `rows`;
  `logo`, `colors`), system stats (`tiles` from `cpu`,
  `memory`, `gpu`, `temperature`, `battery`; one tile is that measure's
  own card — value, recent history and the other readings in its foot —
  and several sit side by side in a row; a tile with no reading, like a
  battery on a desktop, is left out and the group shrinks, and the
  readings refresh every two seconds while the desktop shows),
  screen time (`days`, `apps`; needs the Screen
  time plugin), at a glance (`weather`). GitHub:
  `user`, `online` (default `false`: nothing is fetched until it's on),
  `weeks`, `cell` (a shape), `summary`. Exchange rates: `base`, `pairs`,
  `decimals`, `online` (default `false`; from open.er-api.com). AI usage:
  `read_logs` (default `false`; Claude Code's logs in `~/.claude/projects`,
  never sent anywhere), `days`, `budget_millions` (a weekly meter, 0 =
  none). Network answers are cached in
  `~/.cache/mandara/desktop-feeds/` (GitHub for six hours, rates for
  twelve) and nothing is fetched while the desktop is covered or locked.
- **`weather`** — `layout` = `hero` or `compact`, `location`, `details`
  (humidity and wind), `days` (0 … 7 days ahead, for the ribbon). The
  `hero` card is two panes under one rounded shape: the temperature and
  its icon in the first, the place, the condition in sentence case, and
  the humidity and wind at the foot of the second. From the Weather
  plugin's forecast; redrawn when it changes.
- **`world-clock`** — a tonal card with a **World clock** header: its +
  button opens the widget's Studio settings. `cities` (names or IANA
  zones, in the order they show; empty = the World clock plugin's; names
  it cannot find are skipped), `max_cities` (1 … 8, default 4: how many
  of the list show, in order), `offsets` (hours ahead or behind,
  tomorrow / yesterday), `horizontal` (the cities side by side under the
  header instead of one under another). Redrawn once a minute.
- **`countdown`** — `tiles`: the measures shown, one tile each, from
  `minutes` (minutes left today, in a scalloped badge whose shape is
  `badge_shape`), `week` (days to the weekend), `month` (days to the
  first of next month), `year` (days to the next New Year's Day) and
  `date` (your own date). Pick one tile, two side by side, or all four
  period tiles in a grid; it is the same widget either way. A countdown
  saved before `tiles` existed shows its single `date` tile. The date
  tile keeps `title`, `date` (`YYYY-MM-DD`; empty = the next New Year's
  Day), `show_date` and `count_up` (days since, after the date).
- **`tasks`** (the to-do plugin) — a dark card with a to-do tab and a
  notes tab. `rows` (1 … 10, default 6) caps the tasks and notes shown;
  `list` (a list name or id, empty = every list) picks the tasks, with
  the header count over that list; `show_completed` shows completed
  tasks after the open ones; `tab` (`todo`, `notes`) is the tab showing
  (clicking the other pill switches it, and the choice is kept). Tasks
  tick and delete from their checkbox and ×; a note's row opens it; the
  card's + opens the panel for adding.
- **`card`** — an interactive card on its own small
  surface (`card`, `options`), drawn by the shell's card host. See
  [Desktop cards](#desktop-cards).

The classic clock that predates widgets (`[wallpaper] desktop_clock`,
`clock_style`, `clock_x` / `clock_y` / `clock_scale`, `show_date`,
`show_weather`, `audio_ring`) is moved in once as the widget
`depth-clock` (`desktop.widgets.migrated = true`). From then on, the widget
is the source. Those `[wallpaper]` keys are rewritten from it on load.

```toml
[[desktop.widgets.items]]
id = "clock-1"
kind = "clock"
face = "minimal"
[desktop.widgets.items.place]
anchor = "top-right"
x = -0.06
y = 0.1
```

## Wallpaper slideshow

`[wallpaper.slideshow]`, edited in _Studio → Wallpaper → Slideshow_ or with
`mandara msg wallpaper slideshow …`. Keys added after 0.4.0 default to the
behaviour before them, so an older table keeps its folder, order, interval
and pause.

```toml
[wallpaper.slideshow]
enabled = true
interval_minutes = 30 # 1 to 10080 (a week)
order = "shuffle" # shuffle (each once per round) | random | alphabetical | newest
source = "folder" # folder | playlist
directory = "" # empty: the wallpaper folder
subfolders = false # every sub-folder (else one level, like the picker)
playlist = [] # wallpapers picked for source = "playlist"
light_directory = "" # used instead while the theme is light (empty: the folder above)
dark_directory = "" # …and while it is dark
on_start = false # a new wallpaper each time the shell starts
pause_on_fullscreen = true
pause_on_battery = false
pause_when_locked = true # also while the screens are off
hours = false # only change between `from` and `until` (may cross midnight)
from = "08:00"
until = "22:00"
transition = "desktop" # desktop (wallpaper.transition and crossfade_ms) | fade | wipe | grow | none
transition_ms = 1200 # 100 to 5000, when transition isn't "desktop"
per_display = false # each display its own wallpaper (written to wallpaper.variants.monitors)
```

No timer runs while the slideshow is off. While it is on, one timer sleeps
until the next change. A change that is due but paused is looked at again a
minute later (or when the `from` time comes). Turning `per_display` off
hands the displays showing slideshow wallpapers back to the main one. Your
own per-display choices stay.

## Video wallpapers

Video frames and their surrounding fill color cover the entire display at
fractional scales, including the last row and column of pixels.

Any AV1 clip in WebM / MKV or IVF (`.webm`, `.mkv`, `.ivf`, 8- or 10-bit
4:2:0, audio ignored) can be the wallpaper. Pick it in the picker (video
items carry a badge). Set it with `mandara msg wallpaper set clip.webm`. Or
let `wallpaper random` and the slideshow choose it. It loops seamlessly
behind the clock and the desktop widgets.

- **One decoder per clip.** Every display showing the same clip shares one
  decode thread (pure-Rust rav1d). Each display converts the decoded
  picture straight into its own wallpaper buffer at the clip's resolution.
  The compositor scales it with the fill mode (Tile shows a clip once,
  centred).
- **Stills where a picture is needed.** The first frame is cached as a
  poster (`~/.cache/mandara/posters/`). Crossfades from and to images,
  thumbnails, the lock screen and `wallpaper render-preview` use it. Match
  colors takes the theme from a keyframe in the middle of the clip.
- **On top of the clip.** The clock and widgets sit on top of the clip.
- **Paused, it costs nothing.** No decoding and no timers while the session
  is locked, the screens are off, windows cover the desktop
  (`pause_when`), on battery (`pause_on_battery`) or when the compositor
  stops drawing the desktop. The frame on screen stays. After a minute, the
  decoder is let go and its memory with it. A still wallpaper never starts
  any of this.

| Key (`[wallpaper.video]`) | Default   |                                                                                                |
| ------------------------- | --------- | ---------------------------------------------------------------------------------------------- |
| `pause_when`              | `covered` | `covered` (a tiled or fullscreen window on the visible workspace), `fullscreen`, `never`       |
| `pause_on_battery`        | `true`    | Keep the current frame while unplugged                                                         |
| `max_fps`                 | `30`      | Highest frame rate drawn (1–60); frames above it are skipped, but every frame is still decoded |
| `still_frame`             | `false`   | Show the first frame only: the cost of a still image                                           |

Decoding is the cost of a playing video wallpaper, and it depends mostly on
the clip's detail and bitrate. Measured with a release build in the demo
sandbox (2560 × 1440 output, 16-core Ryzen 9 9950X with other builds
running, synthetic 30 fps clips from `mandara-media`'s `make_test_clip`),
in CPU of one core for the whole shell process:

| clip    | smooth gradients (≈ 0.3–0.5 Mbit/s) | dense texture and grain (≈ 5–9 Mbit/s) |
| ------- | ----------------------------------- | -------------------------------------- |
| 1080p30 | about 55 %                          | about 130–175 %                        |
| 1440p30 | about 95 %                          | about 200 %                            |

Paused, the shell is back at its idle cost (0.2 % in the same sandbox). A
playing clip also holds the decoder's pictures. Plan for about 60–140 MiB
more resident memory at 1080p–1440p. It is released a minute after playback
stops. Smooth, slow loops at 1080p (what Mandara's wallpaper generator
makes) are the efficient choice. Check a clip with
`cargo run --release -p mandara-media --example decode_bench -- clip.webm`.

## Wallpaper generator

The `wallpaper-generator` plugin (opt-in) keeps its settings in
`[plugins.settings.wallpaper-generator]`, edited in _Studio → Wallpaper →
Generator_. Only values that differ from the defaults are written. A
missing or invalid key falls back to its default on its own. Numbers are
clamped to their ranges.

| Key                             | Default        |                                                                                                                                                                                                      |
| ------------------------------- | -------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `recipe`                        | _(empty)_      | The current recipe as the engine's TOML table (`style`, hex `seed`, `palette = { named = "…" }` / `{ custom = [hex…] }` / `{ theme = […] }`, `[params]`); empty: a mesh gradient in Mandara Corniche |
| `tone`                          | `theme`        | `theme` (follow light / dark mode), `dark`, `light`                                                                                                                                                  |
| `size`                          | `display`      | `display` (the 4K class fitted to the primary display's shape), `1080p`, `1440p`, `4k`, `5k`, `8k`, `uw1440`, `portrait4k`, `custom`                                                                 |
| `custom_width`, `custom_height` | `3840`, `2160` | For `custom` (640–16384 px per side, at most 7680 × 4320 = 33 177 600 px in total; a larger area is shortened)                                                                                       |
| `format`                        | `webp`         | `webp` (lossless), `png` (lossless), `jpeg`                                                                                                                                                          |
| `jpeg_quality`                  | `92`           | 60–100                                                                                                                                                                                               |
| `directory`                     | _(empty)_      | Output folder (`~` allowed); empty: `Generated` inside the wallpaper folder, which the picker lists                                                                                                  |
| `apply`                         | `true`         | Set a wallpaper you generate as the desktop background                                                                                                                                               |
| `seed_locked`                   | `false`        | Shuffles and variations keep the layout seed                                                                                                                                                         |
| `variation`                     | `0.6`          | How far variations stray (0.05–1)                                                                                                                                                                    |
| `schedule.enabled`              | `false`        | Opt-in: no timer and no thread exist while it is off                                                                                                                                                 |
| `schedule.every_minutes`        | `360`          | 15 minutes to a week                                                                                                                                                                                 |
| `schedule.mode`                 | `random`       | `random` (any style), `variation` (of the current recipe), `reseed` (the recipe, new layout)                                                                                                         |
| `schedule.kind`                 | `still`        | `still` or `video`                                                                                                                                                                                   |
| `schedule.apply`                | `true`         | Each result becomes the wallpaper                                                                                                                                                                    |
| `schedule.keep`                 | `30`           | Newest generated files kept in the folder (0–1000; 0 keeps all); only files with a recipe sidecar are ever removed                                                                                   |
| `video.seconds`, `video.fps`    | `10`, `24`     | Loop length (2–60 s) and frame rate (12–60)                                                                                                                                                          |
| `video.size`                    | `1080p`        | Size class of loops (`custom` isn't offered: AV1 in pure Rust takes about 30 s for a 10 s 1080p loop)                                                                                                |
| `video.quality`                 | `70`           | 0 (smallest) – 100 (best picture)                                                                                                                                                                    |

Every generated file has a hidden recipe sidecar next to it
(`.<file>.recipe.toml`). `wallgen remix`, the picker's Remix and Studio's
Recent read it. The schedule remembers its last run in
`~/.local/state/mandara/wallgen.toml`. A restart keeps the rhythm. A schedule
that missed runs while the machine was off runs once, shortly after the
shell starts. It never runs in a burst. Turning it on starts the clock. The
first wallpaper comes one interval later.

## Desktop cards

Items of kind `card` (model: `crates/mandara-config/src/desktop_cards.rs`)
are interactive. Each one is its **own small layer surface** on the Bottom
layer (`mandara-desktop`). It is sized to the card, never a full-screen one.
The pointer passes through everywhere outside the card. A surface exists only while its card shows. It is destroyed
when the card hides. `place.*` works as for every widget (anchor, offset,
displays, scale, opacity). Cards keep clear of the bar's reserved edge.
Right-to-left languages mirror the anchor.

| `card`                 | Shows                                                                                                                                                                                                                                                          | `options`                                                                                     |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `now-playing`          | album art (decoded at its display size), title, artist, a wavy progress line, previous / play / next, synced lyric lines with the current one glowing. Only while a player is loaded; fades out `grace_s` after it stops. Redraws once a second while playing, faster while its wave flows. | `width` (280–520), `lyric_lines` (0–4), `squiggle`, `grace_s` (0–60, default 8)               |
| `calendar`             | this month, today highlighted, previous / next / Today, the next `[calendar]` event. Redraws at midnight and when calendars reload.                                                                                                                            | `width` (240–420), `agenda`                                                                   |
| `plugin:<id>/<widget>` | a third-party plugin's desktop widget, drawn by its `desktop-widget` export on a glass card ([PLUGINS.md](../PLUGINS.md#desktop-widgets))                                                                                                                      | `width` (120–720), `height` (60–640), `numerals`, `calendar`, `language` (told to the plugin) |

```toml
[[desktop.widgets.items]]
id = "card-1"
kind = "card"
card = "now-playing"
[desktop.widgets.items.options]
width = 360
[desktop.widgets.items.place]
anchor = "bottom"
```

## Desktop menu

`[desktop.menu]` shapes the desktop's right-click menu (model:
`crates/mandara-config/src/desktop_menu.rs`; Studio → Desktop → Context
menu). A file without it gets the ring with every item. The menu's
surface exists only while it shows. It has no timers. It keeps no state
once closed.

Labels in the middle wrap to two lines, then shorten with an ellipsis.
Text and shortcuts stay inside the circle with padding. Smaller circles
prioritize the label when a shortcut would crowd it.

| Key         | Values                                                                                                                                                                 | Default             |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------- |
| `style`     | `ring` (icon buttons round the click), `classic` (the glass list) or `poster` (grouped pill rows in a compact card at the click)                                        | `ring`              |
| `labels`    | `hub` (the middle names the item under the pointer), `around` (a label beside it, outside the ring), `always` (every item named under its icon; the ring grows to fit) | `hub`               |
| `gesture`   | `both`, `click` (right-click, then click an item), `drag` (hold the right button, move toward an item, let go; letting go anywhere else closes it)                     | `both`              |
| `submenu`   | when Add widget's outer ring opens: `hover` or `click`                                                                                                                 | `hover`             |
| `radius`    | centre to the items, logical px (80–160; it grows on its own when many items need room)                                                                                | `100`               |
| `item_size` | an item's button, logical px (36–56)                                                                                                                                   | `44`                |
| `opacity`   | the glass (0.6–1)                                                                                                                                                      | `0.96`              |
| `animation` | `follow` (Studio → Motion's popup speed, feel and reduced motion) or `own`                                                                                             | `follow`            |
| `speed`     | with `animation = "own"`: playback speed (0–3, 0 opens and closes at once); reduced motion still applies                                                               | `1`                 |
| `items`     | the items in menu order (below)                                                                                                                                        | every built-in item |

`[[desktop.menu.items]]` lists the items in order, each with an `id` and
`enabled`. The built-in ids are `edit-desktop`, `add-widget`,
`toggle-widgets` (shows only while the desktop has widgets),
`change-wallpaper`, `next-wallpaper` (with a slideshow or its folder),
`themes`, `displays`, `terminal`, `screenshot` and `studio`. A built-in
missing from the list comes back at the end, switched on. An unknown id is
skipped. Up to eight `custom` items run a program of your own. Each has
`label` (up to 40 characters), `icon` (a bundled icon name) and `command`.
Command is the program and its arguments as a list. It starts directly in
your home folder, never through a shell.

```toml
[desktop.menu]
style = "ring"
labels = "hub"
gesture = "both"

[[desktop.menu.items]]
id = "edit-desktop"
enabled = true

[[desktop.menu.items]]
id = "custom"
enabled = true
label = "Files"
icon = "folder"
command = ["nautilus", "--new-window"]
```

## Calendar accounts (`[calendar]`)

Studio → Date, time & location → **Calendar accounts** manages the
sources behind the clock panel, the agenda and reminders. Add an
account there, or with `mandara msg calendar add`,
`calendar add-google`, `calendar add-caldav` or `calendar add-vdir`.
Each entry in `calendar.sources` takes these keys:

| Key                            | What it means                                                                                          |
| ------------------------------ | ------------------------------------------------------------------------------------------------------ |
| `kind`                         | `ics` (default), `caldav`, `google` or `vdir`. Sources from before account kinds load as `ics`.       |
| `id`                           | The account's stable id. It scopes the keyring items and the cached sync; Studio assigns it for you.   |
| `name`, `color`, `enabled`     | Display name (empty falls back to the address), `#rrggbb` dot colour, and whether the account syncs.  |
| `location`                     | ICS address or file, CalDAV discovery root, or vdir folder. Unused for Google.                        |
| `username`                     | CalDAV username or e-mail (your Apple Account e-mail for iCloud).                                     |
| `provider`                     | `icloud` uses Apple's discovery address and ignores `location`; empty is a custom CalDAV server.      |
| `calendars`                    | Collection ids to sync. Empty syncs every discovered calendar; for Google, the ones ticked in its sidebar. |
| `credential_source`            | `secret-service` (default) keeps the CalDAV app password in your desktop keyring. `file` reads it from `password_file` instead. |
| `password_file`                | Path of the CalDAV password file (read-only to Mandara). Only with `credential_source = "file"`.      |

Accounts are read-only. Google connects through your browser: sign-in
runs through the Noctalia project's OAuth broker, which holds the
client secret and stores nothing. Mandara keeps only the refresh
token, in your keyring under the account id; disconnecting deletes it.
CalDAV works the same way, with an app password from the keyring or
the file above.

Network accounts sync 30 days back to 180 days ahead and cache their
last good sync per account, so events and reminders keep working
while a server is unreachable or Mandara is offline. ICS
subscriptions keep their previous behaviour (cached as calendar text).
Plain HTTP is refused for accounts except on your own machine, because
these requests carry passwords.

## Side bar

`bar.position = "left"` or `"right"` puts a slim vertical bar
(`bar.vertical_width`, 32–64, default 40) on that edge. It is always drawn
as the edge frame (`bar.layout` is kept for when you move it back), it
reserves exactly its width (an exclusive zone on its side) and takes input
only on itself. Zones run top → middle → bottom: start group at the top,
center group centred, end group at the bottom. Plugins draw a compact
column form. Examples are stacked clock digits, number-only tags in a
column, tray icons stacked, and icon over value for sound and mini stats.
An item whose content is still wider than the bar is left out of the side
bar. Panels and the main menu grow sideways out of the bar (the same morph,
turned 90°). The launcher keeps its own edge and opens beside the bar.

`bar.screen_frame` draws a thin border (`bar.frame_thickness`, 2–16,
default 6) round the rest of the display, joined to the bar with concave
corners. It reserves no space of its own (keep the compositor's outer
gaps at least that wide) and never takes clicks. A flush top or bottom
edge frame or hairline can have it too. It draws strips on the three edges
the bar doesn't cover. The bar's corner curves move in to them. Without a
screen frame there are no corner curves at the screen's sides: the bar ends
square at the edge, and `bar.flare_radius` still curves its panels and its
flush sidebar where they pour out of it. A joined side bar meets the bar
and the far edge square then too; its panels keep `side_bars.flare_radius`.
A side bar joined to the bar
replaces the strip on its edge.

Auto-hide doesn't apply to a side bar. The dock can't share its edge. It
moves to the bottom there. The sidebar slides out beside the bar when they
share an edge. Its hover trigger is then off. Open it from the bar or
`mandara msg sidebar toggle`. The power dock's hover trigger is off on the
bar's edge. `mandara msg bar position left|right|top|bottom`.

### How a flush sidebar joins the bar

A flush sidebar (`sidebar.look.attach = "flush"`) is one piece with an
attached bar. It uses the bar's own fill. It also has concave fillets of
the bar's flare radius wherever its inner edge meets the bar or a screen
edge.

- **Edge frame:** it hangs from the frame. A fillet is tucked under the
  frame. Another goes into the far screen edge. The frame's screen corner
  on that side moves to the sidebar's edge as it slides out.
- **Hairline:** square joints (the hairline has no flares) and the accent
  line turns down the sidebar's inner edge.
- **Notch:** the sidebar rises to the notch's edge. Once it reaches the
  notch, the two merge. The notch ends square at the sidebar, with a fillet
  under it. A sidebar narrower than the gap beside the notch hangs
  from the edge on its own shoulder.
- **Side bar:** beside a bar on its edge, it continues the strip. It
  carries the bar's top and bottom fillets (or the screen frame's corners)
  to its own edge. On the other edge, it flares into the top and bottom
  edges.

Glass pills, the island, the micro pill and a floating frame leave nothing
to join, so the sidebar floats there, `sidebar.look.margin` clear of the
screen edges and the bar.

### Item shapes and bar styles

With `bar.item_capsules` on, every bar item sits on a shape of its own:

```toml
[bar]
item_capsules = true
item_shape = "tile" # capsule | tile (Material corners) | squircle | connected (a group whose items touch)
icon_shape = "circle" # match (the item shape) | circle | cookie | clover | flower | burst | squircle
icon_fill = "accent" # match (capsule_fill) | accent | tertiary: solid tones icon items are drawn in
item_inset = 6 # 0–14: space between the items and the bar's long edges (default 3)
```

An icon-sized item (about as long as it is thick) takes `icon_shape`. Any
shape but `match` also makes it square, so it reads as a round button. The
round Material 3 Expressive shapes are painted from overlapping circles,
so over a see-through bar (`bar.opacity` below 1) they draw as plain
circles. `side_bars.icon_shape` does the same for a side bar's pill items
(`match` follows the bar). `bar.height` goes up to 60 for the taller
styles.

**Bar styles** set all of this at once. Find them in Studio → Bars →
Presets (_Expressive_, _Tile dock_, _Rail_, _Segmented_, _System monitor_,
_Stanley Bridge_, _Pharos Beam_, _Raml Tram_, _Taskbar_). Or use
`mandara msg bar style expressive|tile-dock|rail|segmented|system-monitor|stanley-bridge|pharos-beam|raml-tram|taskbar|none`.

_Taskbar_ is a full-width bottom bar. The workspaces sit at its start. The
launcher and the **Taskbar** item are centred. The clock is stacked over
the date on the right. The `taskbar` item holds the dock's pinned apps. It
then holds every app with a window, from the window list. On a compositor
without a window list, the compositor's own client list marks what runs. A
click starts the app.
The Taskbar item's own settings (Studio → Plugins → Taskbar,
`[plugins.settings.taskbar]`) leave it as it always looked until you change
them. `material` is `none`, `classic` or `liquid` (liquid: a tray of the
dock's glass under the buttons, at the bar's height). `grain` and
`grain_amount` cover the tray's [grain](#surface-grain). `indicator` is
`line`, `dot`, `dots`, `glow` or `none`. `focus_style` is `tint`, `raised`,
`accent` or `none`. `labels` is `none`, `focused` or `running`.
`label_width` is 48–240 px. `group_windows` on means one button per app.
Off means one per window, named after its title. Other keys are
`window_count`, `urgent` (apps asking for attention turn coral, on by
default), `icon_size` (14–24 px) and `spacing` (0–12 px).
A style sets the layout, edge and height. It sets the item and icon shapes
and colours, insets and spacing, and the screen frame. It sets the notch's
width for _Pharos Beam_. It sets the bar font. _System monitor_ uses your
monospace font, `typography.bar_font`. For _Expressive_ and _Raml Tram_, a
style adds a rail joined to the bar (`[side_bars]`, left side on, right
side off: scalloped buttons for Expressive, flowers for Raml Tram).

The bar remembers it as `bar.style`. Picking any other preset or a Look
first puts every field the style changed back to its default.
`bar style none` does the same. Studio's presets can lay out their own items too
(_Use the preset's items_). `bar style` never does.

Whatever a preset or a Look lays out on the bars is recorded
(`bar.layout_items`, and `bar.style_items` for what a style adds while
keeping your items). The next one takes exactly that away. An item is yours
when you placed or moved it in Studio's layout designer (`bar.yours`). It
is also yours when no preset put it there. A config from before this was
recorded counts the shipped bar and side bars as theirs. It counts the
active Look's and the active style's own items as theirs too. Everything
else counts as yours.

Your items come back after every switch, never twice. They return in their
zone. In the start and middle zones, they sit after the layout's own items.
In the end zone, they sit before them. That keeps the session button at the
far end. An item on a side bar that stops showing moves to the bar's zone
in the same place (top → start, middle → middle, bottom → end). A plugin
you removed never comes back. The plugins your items and desktop widgets
need stay on. Switching back and forth gives the same bar every time.

While a bar draws its items on tiles of their own (every style, and a
side bar with pill items), the workspace / tag buttons take its shapes
too. Each tag is a flower, cookie, burst, squircle, tile or a piece of a
connected group. It shows the icon of the app on it. It shows its number
when it's empty. It also shows its number when
`[plugins.settings.workspaces] app_icons = false`.

### Bar commands

`mandara msg bar hide` puts the bar away and frees its space until
`mandara msg bar show` (or `bar toggle`). Touching its edge still peeks it
out, as with auto-hide. It isn't saved. A restart brings the bar back. A
side bar always stays.

## Side bars (`[side_bars]`)

Besides the main bar, a slim **left and right side bar** can hold plugin
chips. It holds icons, pills and islands. It never holds widget cards.
Each side has three groups (top, middle, bottom). A chip opens its plugin's
panel sideways out of its bar, on that monitor only, like a chip in the
main bar. Plugins
draw their column form there (stacked clock digits, a vertical workspace
strip, icon over value), whatever edge the main bar is on. Side bars
appear on the outputs that show the bar (`[displays.surfaces.bar]`), and
never on the main bar's own edge. They are off by default:

```toml
[side_bars]
enabled = false # the master switch
joined = true # one frame with the top / bottom bar (see below)
shape = "pills" # separate side bars: pills | island | slab
width = 40 # 28–72 px
edge_gap = 6 # 0–32: gap to the screen edge (separate) and around the end groups
chip_size = 34 # 16–72: an item's extent across the bar (at most the width)
chip_padding = 7 # 0–20: space above and below an item's content
chip_spacing = 4 # 0–24: gap between items
chips = "icons" # icons | pills (a pill per item) | island (one per group)
icon_shape = "match" # pill items about as long as they're thick: match (the bar's icon_shape) | circle | cookie | clover | flower | burst | squircle
chip_fill = 1.0 # 0–3: strength of the pill / island wash
align = "screen" # middle group: screen (middle of the edge) | between | start | end
corner_radius = 16 # 0–36: pills, island, slab and items (times Style → roundness)
flare_radius = 18 # 0–40: the curves where it meets the bar, the screen edge and its panels
opacity = 1.0 # separate side bars: background opacity (0–1)
tint = 0.0 # separate: share of the side's accent in the fill (0–0.6)
glass = false # separate: your wallpaper, frosted, under the fill
rim = true # separate: the specular rim light…
rim_intensity = 1.0 # …and its strength (0–2)
shadow = true # separate: a soft shadow (strength: bar.shadow_strength)
reveal_delay_ms = 150 # unpinned: rest on the edge this long to slide it out (0–1500)
hide_delay_ms = 600 # unpinned: it slides away this long after the pointer leaves (0–3000)

[side_bars.left]
enabled = true
pinned = true # stays, with its depth reserved so windows tile beside it
accent = "theme" # theme | secondary | tertiary | emerald | amber | coral
top = ["workspaces"]
middle = []
bottom = ["wallpaper", "screenshot"]

[side_bars.right]
enabled = true
pinned = true
accent = "theme"
top = ["clock"]
middle = ["power"]
bottom = ["notifications"]
```

Each side bar can also have a look of its own, over the shared one. Any
key left out follows the shared `[side_bars]` setting (`chips`,
`icon_shape`) or the bar's (`item_shape`, `icon_fill`):

```toml
[side_bars.right]
chips = "pills" # icons | pills | island
item_shape = "squircle" # capsule | tile | squircle | connected
icon_shape = "squircle" # match (like the other items) | circle | cookie | clover | flower | burst | squircle
icon_fill = "accent" # match (the wash) | accent | tertiary
item_inset = 3 # 0–20: space between the items and the bar's long edges (sets the item size)
style = "tile-dock" # the bar style that set these (see below)
```

A **bar style for one side bar** sets those keys at once. Use Studio → Bars
→ Sidebars (the _Style_ chips above each bar's groups). Or use
`mandara msg side-bar style left|right expressive|tile-dock|rail|segmented|none`.
The command covers the four original styles. The newer ones shape the
whole bar. It shapes that bar alone. The main bar, the other side bar and
the shared settings stay as they are. Another style, or `none` (_Shared_),
clears exactly what the last one set. A side bar you shaped by hand is
never cleared.

- **Joined (the default).** The top (or bottom) bar and the side bars
  become one frame, like a puzzle piece. Each side bar is a column of the
  bar's own fill hanging from it. It has concave curves where it meets the
  bar and the far screen edge. The bar is drawn as the **edge frame** while
  they're joined (not floating). `bar.layout` and `bar.floating_frame` are
  kept. They come back when they're separate. The frame shares the bar's
  material (`bar.opacity`, `bar.tint`). The separate-only material settings
  above don't apply. Only a top or bottom bar joins. Beside a left or right
  main bar, the other side bar floats.
- **Separate.** Each side bar floats `edge_gap` clear of its edge, below
  the bar's reserved band. It can be a glass pill per group, one island
  packing the groups, or a slab along the whole edge. Panels pour out of
  the slab. They float beside pills and islands. They have their own
  opacity, accent tint, frosted glass, rim light and shadow.
- **Pinned or not.** A pinned side bar reserves its depth (plus
  `bar.window_gap`) as an exclusive zone. Unpinned, it slides off its
  edge and reserves nothing. Resting the pointer on that edge for
  `reveal_delay_ms` brings it back. It stays out while the pointer is on it
  or one of its panels is open.
- While a side bar holds the sidebar's edge, the sidebar is not used. That
  includes its hover trigger, pin and reserved space. `[sidebar]` is kept
  unchanged. It comes back when side bars are off or that side is switched
  off. The power dock's hover edge is off on
  an edge with a side bar.

Arrange each group's plugins in Studio → Bars → Sidebars. Its picker
gives each edge a side bar, the sidebar or nothing. An edge holds one of
them. A preset's rail changes only with its preset. The side bar section
below shows each side bar's top, middle and bottom groups. It also shows
their behavior, shape, items and material.
Commands: `mandara msg side-bars on|off|toggle`, `side-bars join
on|off|toggle`, `side-bar pin left|right [on|off|toggle]`, `side-bar show
left|right [on|off|toggle]`, `side-bars status`.

## Main menu

Right-clicking empty bar space opens the main menu (`bar.right_click`).
A split bar (glass pills, the island, the micro pill, the notch, and the
_Segmented_ and _Tile dock_ styles built from them) has gaps between its
pieces. Those gaps are the desktop. A right-click there opens the desktop's
menu. To have the main menu there too:

```toml
[bar]
right_click_gaps = true # default false: the gaps are the desktop

[panels]
menu_rail_height = "stretch" # hug (the default): as tall as its buttons
```

With `right_click_gaps` on, a right-click anywhere in the strip the bar
takes along its edge opens the main menu. That includes between its pieces,
past its ends, and in the margin between a floating bar and the screen
edge. The desktop's menu is still a right-click anywhere else on the
desktop. The main menu's **Apps & tools** page gains a **Desktop menu**
tile. The tile opens it where you clicked.

Studio shows the setting (Bars → Bar → Behaviour → _Main menu in the bar's
gaps_) locked in three cases. It locks it for a full-width bar or a side
bar (no gaps). It locks it while clicks pass through empty bar space. It
locks it while empty bar space opens the desktop's menu itself.

`menu_rail_height = "stretch"` (Bars → Drop-down panels → Main menu →
_Rail height_) makes the main menu's rail as tall as the panel beside it.
Buttons spread evenly over that height. Each sits in a slot of the same
height. The gaps between them are equal. The divider stays halfway between
the pages and the shortcuts. With tile patterns on
(`panels.menu_patterns`) a mashrabiya lattice in the tiles' accent rises
from its foot behind the lowest buttons over a soft wash and fades out on
its way up.
Beside a panel no taller than its buttons it
looks like the hugging rail.

## Looks

`[looks]` remembers which one-click look is applied. `active` is a built-in
look's id or one of yours. Empty means your own setup. `wallpaper_colors`
takes the palette from the current wallpaper with the look's scheme instead
of the look's own seed.

A look (`crates/mandara-config/src/looks.rs`) owns exactly what it writes.
It owns the palette (`theme.source`, an HCT palette from an OKLCH seed,
`theme.mode` and `theme.adjustments`). It owns the bar. That includes its
layout, edge, frame and opacity. It includes a whole bar style with its
height and rail. It owns the items **it** lays out. It owns
`typography.ui_font` / `display_font`. It owns `style.radius_scale` and its
**component designs**. Component designs are one of the Components presets
below, written to `style.*`. `looks.keep_components = true` keeps yours
instead. It owns the desktop widgets **it** adds (`looks.widgets`: their
ids and fingerprints). It owns the settings it names on top. Those settings
are the dock, the motion feel, the launcher look, the notification corner,
bar auto-hide, hot corners and the ink style. They are recorded in
`looks.settings`, so the next look puts back what it changed. It owns the
plugins it switched on or off.

Everything else is yours. No look touches it. That includes the wallpaper
image. It includes the desktop widgets you added or changed (ids, places,
settings). A look's widget you move becomes yours and stays. It includes
your bar items (see _Your items stay_ above). It includes the plugins you
switched on. The dock is the only exception. A look without one switches it
off while it's on. Redmond and the looks with a bottom bar are looks
without one. The next look switches it back on. It includes the bar's size
unless the look carries a bar style. It includes every other setting.

A config written before looks recorded their widgets is read safely.
Widgets equal to the active look's own are its. The rest are yours.
_Restore my look_ also brings back widgets an older look replaced. Designed
themes (palette presets such as Catppuccin) only set colours. They carry no
component designs. They combine with any components. Applying one from your
own setup first saves the paths it touches as the look profile **Before
looks** in `~/.config/mandara/profiles/`. Switching between looks keeps
that snapshot. _Restore my look_ / `mandara msg look restore` applies it
back. `mandara msg look list`, `mandara msg look apply <id>
[wallpaper-colors]`.

New snapshots include all nine plugin groups across the main and vertical
bars. Restoring keeps their original positions, including hidden groups,
while retaining plugins added during a Look. Older snapshots cannot recover
vertical positions that were never recorded.

| id                | Look                                                                                                                                                                            | Components     |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------- |
| `corniche-dusk`   | rose glass pills, stacked-digits clock, now-playing card                                                                                                      | Classic        |
| `pharos-ink`      | monochrome hairline bar with mini stats, clock, calendar card                                                                                                          | Minimal        |
| `montaza-crimson` | red island bar, calligraphy clock                                                                                                         | Expressive     |
| `qaitbay-forest`  | green edge frame, giant classic clock in the centre, dock now-playing chip                                                                                                 | Material You   |
| `anfushi-wave`    | ocean micro pill                                                                                                                      | Expressive     |
| `night-frame`     | violet side bar with screen frame, calendar card                                                                                                       | Brutalist soft |
| `redmond`         | a Windows 11-style desktop: the _Taskbar_ style (launcher and apps centred, stacked clock), notifications bottom right, the launcher's drawer from the bottom, no dock, light   | Minimal        |
| `cupertino`       | a macOS-style desktop: a slim top menu bar (launcher, focused app, status items, clock), the magnifying dock, a Spotlight-style search (Beacon), notifications top right, light | Classic        |
| `corniche-frame`  | the _Expressive_ style in a framed screen                                                                                                        | Expressive     |
| `raml-line`       | the _Raml Tram_ style, stacked digits, now-playing card                                                                                                                       | Material You   |
| `lighthouse-rail` | the _Rail_ style only, giant numerals, calendar card                                                                                                                            | Expressive     |
| `phosphor`        | the _System monitor_ style in monospace, pixel clock                                                                                                     | Brutalist soft |
| `pharos-lantern`  | the _Pharos Beam_ style, ring clock                                                                                                                                             | Expressive     |
| `stanley-arches`  | the _Stanley Bridge_ style, analog clock                                                                                                                         | Material You   |
| `souk-tiles`      | the _Tile dock_ style, a clock of boxes, light                                                                                                                                  | Classic        |
| `sea-glass`       | the _Segmented_ style (no bar, only islands), ring clock, music and calendar cards                                                                                              | Expressive     |
| `library-desk`    | the _Productive_ bar at the bottom (tasks, notes, focus timer), minimal clock, calendar, light                                                                                  | Minimal        |
| `ink-rush`        | a cel-shaded comic desktop: `[style.ink]` outlines, hard shadows and halftone, inked widget plates, the dock, bouncy motion, light                                              | Expressive     |
| `zen`             | one tiny auto-hiding pill, hot corners (launcher, notifications, overview, session), stacked digits                                                                                 | Minimal        |

The looks that name another app's desktop carry no logos, fonts or
artwork of theirs: they are arrangements of Mandara's own bar styles,
icons, fonts and settings.

### Your own Looks

Change anything a look owns after applying it. Studio keeps the result as
a **child look**. Its name is _‹Look› · Custom_. It is renamable. The file
is `~/.config/mandara/looks/<id>.toml`. It is made once per look per Studio
session. It updates as you go on. A check runs 1.5 s after your last change,
off the UI thread. Studio does the check while it runs. It also does the
check when it starts, for changes made meanwhile from the desktop edit mode
or `mandara msg`. _Save as new Look_ keeps it under a name right away. A
built-in look is never written.

A child records its built-in **parent**. It records only what you changed
(a delta). Applying it applies the parent and then your changes. A parent
improved in a later release passes on everything you didn't change. Your
looks sit in the gallery beside the built-in ones (badge _Yours_, the look
they come from). They are applied, renamed, duplicated, exported and
deleted like built-ins. Built-in looks export too.

```toml
# ~/.config/mandara/looks/corniche-dusk-custom.toml
format = 1
id = "corniche-dusk-custom"
name = "Corniche Dusk · Custom"
author = ""
parent = "corniche-dusk"
created = "2026-11-11"
wallpaper_colors = false
unset = [] # look-owned settings you unset (dotted paths)

[settings.bar] # what differs from the parent
position = "bottom"

[settings.typography]
ui_font = "Google Sans Flex"

# [[widgets]] …            # only when the look's own widgets differ from the parent's
```

**Export and import** (`mandara msg look export <id> [file]`, by default
`~/Downloads/<id>.mandara-look.toml`; `look import <file>`; Studio's
_Export_ button and _Import a Look…_, the desktop portal's file picker). A
look file carries no assets. It carries nothing personal. Its colours are
a seed, a built-in theme or the _wallpaper colors_ flag. The importer's own
wallpaper drives it. A wallpaper path is never written. It carries no file
paths, commands, output names, pinned apps, plugin settings or credentials.
It carries only portable desktop widgets. Those are clocks, dates and the built-in cards, on every
display.

On import, a file is refused in several cases. It is refused when it is
over 64 KiB. It is refused when it is malformed. It is refused when it is
of a newer `format`. It is refused when it is based on a look this version
doesn't have. It is also refused when it holds an unknown key. That covers
a setting outside what a look owns, a value that doesn't fit, a path-like
value (`/`, `\`, `..`, `~`), a command, a theme that isn't built in, or a
widget that isn't portable. Nothing in a file is ever run. An imported look
gets an id of its own (never a built-in's). It gets a numbered name when
the name is taken. A config from before this release loads unchanged. If
you're on a built-in look with tweaks, the first check (when Studio next
runs) makes the child from what differs.

### Ink style

`[style.ink]` draws surfaces like a comic. Any look can use it. You can use
it too (Studio → Themes → Fine-tune → _Ink_).

```toml
[style.ink]
outline = 3.0 # px, 0–6: an ink outline round bar items, panels, popups,
#   the launcher, the dock, notifications and cards (0: hairlines)
shadow = 5.0 # px, 0–10: a hard offset ink shadow instead of the soft one
texture = "halftone" # none | halftone (dots) | hatch: shading in the far corner
bubbles = true # notifications pop up as comic speech bubbles, the tail
#   toward the notification corner (not inside a drawer
#   joined to the bar)
```

The ink has a touch of the accent's hue. It is near black on light surfaces.
It is a light ink on dark ones. It sits over a near-black hard shadow. The
edge stays strong in both schemes. Outlines replace the glass rim.

A speech bubble's tail sits on the bubble's side toward the screen's edge.
Sides are physical sides, like the notification corner. The tail sits near its top or its foot. It is
part of the area that takes clicks. Bubbles pop in with a little overshoot.
They appear at once with reduced motion. Outlines stay crisp. A hand-drawn
wobble would need every edge drawn as a path instead of the GPU's rounded
rectangles. That would cost on every frame. The textures are one cached
image each. Each is drawn once on first use. Nothing animates. Text keeps
its surface colours, so contrast is unchanged.

### Surface grain

A fine texture a surface can wear. One settings table covers every surface
that offers it. Grain is off by default. The dock uses `[dock.grain]`. The
taskbar's tray takes its style and strength from
`[plugins.settings.taskbar]`.

```toml
[dock.grain]
style = "film" # none (default), fine, film, paper, speckle
amount = 0.05 # strongest speck's alpha, 0–0.12
scale = 1.0 # speck size, 1–3 logical px
contrast = 1.0 # 0.5–1.5: higher makes strong specks stand out
tint = "neutral" # or "surface": specks in the hue of the theme's surfaces
seed = 0 # another random field
```

The same table grains the rest of the shell, each surface on its own and
all off by default (Studio → Themes → Components → Grain):

```toml
[grain.studio] # Mandara Studio, behind its pages
style = "paper"
[grain.cards] # cards and grouped lists, in the shell and in Studio
style = "fine"
[grain.bars] # the bars and their capsules
[grain.launcher] # the launcher
[grain.panels] # drop-down and plugin panels
```

Tiles are drawn once off the UI thread and shared. A surface without a
style draws nothing.

_Fine_ is an even single-pixel sand. _Film_ is soft clumps like fast film.
_Paper fibre_ is short horizontal fibres over a faint tooth. _Speckle_ is
sparse dark flecks on a clean surface. Every number is clamped to its range
when read. Each distinct grain is one 128 × 128 tile. It is drawn once on a
background thread. It is painted pixel for pixel (crisp at fractional
scales, and still while a surface grows or slides). At most six tiles are
kept. The least recently used leaves the GPU atlas first.

## Launcher placement

```toml
[launcher.look]
position = "bottom-center" # center | top-left | top-center | top-right | bottom-left | bottom-center | bottom-right
align_to_button = true # in the bar's launcher-button zone, grow out of the button
width = 600.0 # attached (440–960)
height = 560.0 # attached, tallest it grows (240–1000)
center_width = 720.0 # the floating card (480–1280)
center_height = 640.0 # (240–1000)
dim = 0.0 # 0–0.7; a bar the launcher hangs from stays bright
type_in_overview = false # typing in Niri's or Umbriel's overview opens the launcher with it
```

- **Attached at the bar's edge** it grows out of the bar exactly like a
  drop-down panel. The edge frame pours it out with concave flares. Flares
  use the same radius, flare and fill as panels. Floating pills and the
  island get a floating card the panels' `gap` away. Left / right follow the visible bar's
  ends, including a notch, micro pill or island, while staying inside the
  display. With `align_to_button`, a placement whose third of the bar
  holds the bar's launcher button centers on the button and morphs out of
  it.
- **At the other edge** (or on a display without the bar) it opens from the
  bare screen edge. The edge-frame style uses flares (the shipped bottom
  drawer). The floating styles are flush with rounded inner corners.
- **Center** floats a larger card in the middle (scale + fade), clear of the
  bar and the dock.
- With the **dock** on, bottom placements and the center card float above
  the dock (never covered by it), and the launcher opens on click only.
- The open animation follows `[panels] animation` (morph / slide / none)
  and `[panels] spring`. Reduce motion makes it appear at once. Left and
  right are physical sides.
- Older configs' `position = "bottom"` / `"top"` load as `bottom-center` /
  `top-center` (the next save writes the new spelling). `width` stays the
  attached width.
- `mandara msg launcher placement <mode>` sets it. It is live, even while
  the launcher is open. Without an argument, it reports the current one.

## Launcher looks

Ready-made looks set the launcher's style, layout and placement in
one click (Studio → Launcher → Launcher looks, or `mandara msg launcher
look <id>`). Every value stays editable afterwards. The look then shows as
customized. `mandara msg launcher looks` lists them as JSON with the
applied one marked (`"active": "custom"` after your own changes).
Settings that do not apply under the current style or layout are shown
locked in Studio, with the reason. Beacon ignores placement, so its
placement and attached-size rows lock; the Beacon bar's own rows lock
under every other style; the Poster's search field always stays on top,
so its side choice locks; and the grid rows lock unless the Grid layout
is on (Beacon's Apps mode is a grid either way).

| id                  | Look                                                                                                                                                     |
| ------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `classic` (default) | the list launcher: a drawer rising from the bottom edge, search next to the edge                                                                         |
| `grid`              | every app as a large icon in a card in the middle, category chips above, the screen dimmed a little                                                      |
| `beacon`            | a centred glass search bar in the upper part of the screen in the style of macOS Spotlight, mode buttons beside it, grouped results under it as you type |
| `poster`            | a poster card in the middle: your word as the giant search field, the result Enter opens as a bright strip, the rest as pills (large icons with the Grid layout) |

```toml
[launcher.look]
style = "classic" # classic | beacon (a centred search bar; the placement doesn't apply) | poster (a poster card on Classic's placement)
layout = "list" # list | grid
grid_columns = 6 # most tiles per row (3–10); fewer fit a narrower launcher
grid_icon_size = 48.0 # px (32–96)
grid_categories = true # All / Pinned / category chips above the grid (Tab switches)
group_results = false # a Top hit, then headings: Applications, Actions & settings, Files…
hints = false # keyboard hints under the results
beacon_width = 680.0 # the Beacon bar, px (480–960); its mode buttons sit beside it
beacon_top = 0.24 # the Beacon bar's top, a share of the screen height (0.08–0.45)
```

- **Grid** shows while nothing is typed and while you type plain words.
  Prefixed searches (`:` `@` `#` `*` `~` `>`), `/` and `=` switch to the
  list. Columns follow the launcher's width and the icon size, capped by
  `grid_columns`. Arrows move in two dimensions (left / right swap in
  right-to-left languages), Enter launches, Tab / Shift+Tab switch the
  category, and tiles reflow with a spring as you type. Rows are
  virtualized. Only visible tiles lay out and decode their icons.
- **Beacon** floats a 56 px glass capsule centred across the screen. Its
  top is at `beacon_top`. It is never under the bar or over the dock. Round
  mode buttons sit at its reading end. They are Apps, Files, Actions and
  Clipboard. You can also use Ctrl+1–4. A mode's button hides while its
  provider is off. Results sit in their own glass card under it. They
  appear once you type or pick a mode.
  Tab / Shift+Tab moves between search and the available mode buttons.
  Enter or Space selects the focused mode. Typing or pressing a result
  navigation key returns focus to search. This follows reading order in
  right-to-left languages too.
  Apps shows the grid. Backspace on an empty field or Esc leaves a mode.
  It uses the panels' fill, opacity, rim and shadow, so it follows your
  theme in light and dark.
- **Poster** is a poster card on Classic's placement: it opens where you
  put it, at your width and height, over your dim, with the same springs.
  The search field, expanded to a giant word, sits on top. Its typed prefix
  (`/`, `=`, `:`, `@`, `#`, `*`, `~`, `>` or `!`) as a token beside the
  text and the result count at its right end. The selected result gets a
  full-width primary strip under it: its name or value large with a big
  ↘ right beside it pointing at the footer verb, and its kind at the
  top right. Its detail stays only in its list row below,
  which stays filled as the selection while the strip shows the name
  big. Results are
  separated pills, grouped by kind while you type when `group_results`
  is on. With `hints` on, an empty field offers the provider prefixes as
  pills you can click. The Grid layout shows icon-first tiles instead:
  no card behind the icon, a pastel shape blooming behind the selected
  one. `compact` shortens the pills, `hints` controls the footer hint
  line, and the gear at the top right opens these settings in Studio.
  Nothing matches? The strip turns coral and says so once.
- **Memory:** colour app icons are decoded at the size they are drawn.
  They are capped at 8 MiB while the launcher is open. The least recently
  drawn go first. The visible ones never go first. Every icon and thumbnail
  it decoded is freed when it closes. Nothing runs while it is closed.

## Sidebar tabs

```toml
[sidebar]
notifications_tab = true # the built-in Notifications tab, after yours
always_first_tab = false # true: every opening shows the first tab
add_tab_button = true # the "+" at the end of the tab strip

[[sidebar.tabs]]
id = "overview" # stable id (commands, the last-tab state)
name = "Overview"
icon = "grid"
cards = ["quick-settings", "weather", "media", "todo"]

[[sidebar.tabs]]
id = "focus"
name = "Focus"
icon = "timer"
cards = ["pomodoro", "todo", "notes"] # a widget may sit on several tabs (one shared instance)
```

Configs written before tabs had `[sidebar] cards = [...]`. That list loads
as the first tab, Overview. The next save writes the `tabs` shape. The tab
shown last is state, not config. It is `$XDG_STATE_HOME/mandara/sidebar.toml`
(`last_tab = "focus"`).

## To-do lists and notes storage

To-dos live in `~/.local/share/mandara/productivity.json`. The file holds
`lists` and `todos`. The lists entry has `id`, `name` and `color`. Its color
is a tone `primary` … `urgent` or `hue:<0-359>`. The lists entry also has
optional `icon` and
`show_done`. Each todo has its `list`. Files from before lists load with
every task in the Inbox.

Notes are Markdown files. The notes folder (`storage_folder`) holds the
default topic's notes. Every sub-folder is a topic. `.mandara-notes.toml`
in it keeps topic order, colours, icons and the numeric note ids commands
use. Files stay the source of truth. Edits made in another editor show up
live. Examples are Obsidian and a synced Nextcloud folder. New folders
become topics. Losing the index only loses colours. A note's
file is named after its title and renamed to follow it when you finish
editing. Notes kept in `productivity.json` by older versions are written
out as files on first start and only then removed from the JSON.

## Connected plugin settings

Studio → Plugins → the plugin → Settings writes these keys under
`[plugins.settings.<id>]`. API keys belong in Studio’s masked keyring
field and must not be placed in TOML.

| Plugin           | Key                  | Default and bounds                                                                                                          |
| ---------------- | -------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `translator`     | `provider`           | `deepl-free`; also `deepl-pro` and `libretranslate`                                                                         |
| `translator`     | `server`             | Empty; LibreTranslate only, including any proxy path                                                                        |
| `translator`     | `use_api_key`        | `false` for LibreTranslate; DeepL always needs a key                                                                        |
| `translator`     | `target`             | `EN`, resolved against the provider’s language list                                                                         |
| `translator`     | `auto_delay_ms`      | `600`; how long typing stops before the text is sent (150–2000)                                                             |
| `feeds`          | `feeds`              | Empty; up to 64 `[[plugins.settings.feeds.feeds]]` tables with `url` and optional `title`, `folder` and `color` (`#rrggbb`) |
| `feeds`          | `subscriptions`      | Older space-separated addresses; read while `feeds` is absent                                                               |
| `feeds`          | `refresh_seconds`    | 300; 60–3,600; feeds older than this refresh when the panel opens                                                           |
| `feeds`          | `background_refresh` | `false`; refresh while the panel is closed                                                                                  |
| `feeds`          | `background_minutes` | 60; 15–360                                                                                                                  |
| `feeds`          | `notify`             | `false`; one new-articles notification at most every 30 minutes                                                             |
| `feeds`          | `items_per_feed`     | 50; 10–200, saved articles on top                                                                                           |
| `feeds`          | `retention_days`     | 14; 1–90 days after an article left its feed                                                                                |
| `feeds`          | `images`             | `thumbnails`; also `off` and `all` (pictures inside articles)                                                               |
| `feeds`          | `open_in`            | `reader`; or `browser`                                                                                                      |
| `feeds`          | `mark_read_on_open`  | `true`                                                                                                                      |
| `feeds`          | `bar_style`          | `badge`; also `count` and `icon` (a dot)                                                                                    |
| `feeds`          | `card_folder`        | Empty (every feed); the sidebar card's folder                                                                               |
| `home-assistant` | `server`             | Empty; your instance address                                                                                                |
| `home-assistant` | `entities`           | Empty; up to 24 space-separated entity ids                                                                                  |
| `home-assistant` | `refresh_seconds`    | 30; 5–300                                                                                                                   |
| `phone-connect`  | `refresh_seconds`    | 15; 5–300                                                                                                                   |
| `phone-connect`  | `show_unpaired`      | `true`; pairing still requires confirmation                                                                                 |

[Connected plugins](integrations.md) explains their behaviour and privacy.

### Launcher button artwork

Studio → Launcher → Button icon offers the phoenix, thirteen bundled colour
SVG alternatives, system icons and your own image. The phoenix and bundled
artwork use a larger canvas that fits the current bar height. Bar icon scale
still controls their size. Only drawn icons are decoded, at the display scale.
For example, `mandara msg config set /appearance/launcher_icon mandara:teal-hourglass`
selects the bundled hourglass without relying on an installed icon theme.

### Dux Icons

`[appearance.dux_icons]` draws your icon theme from the palette with
[Dux Icons](https://github.com/duxlabs-dev/dux-icons), generated in Rust
inside Mandara. `enabled = false`: when you turn it on, Mandara's launcher,
dock and tray use the generated theme (`~/.local/share/icons/dux-icons`)
instead of `appearance.icon_theme`, and it is rebuilt in the background
whenever your palette or a setting changes.

Icons are drawn Material You style: a container tone behind the shape. A
dark look gets dark tiles with a light shape, a light look light tiles with
a dark one. `scheme` follows the shell by default; `light` or `dark` keeps
the icons in that look even when the shell is in the other one.

| Key               | Default        | What it is                                                                                |
| ----------------- | -------------- | ----------------------------------------------------------------------------------------- |
| `enabled`         | `false`        | Generate the theme and use it for Mandara's icons                                          |
| `scheme`          | `"system"`     | Which look the icons take: `system` (the shell's light or dark), `light` or `dark`          |
| `shape`           | `"squircle"`   | Tile shape: `squircle`, `rounded`, `circle`, `cookie`, `clover`, `hexagon` or `square`     |
| `app_style`       | `"color"`      | How app artwork is drawn: `color`, `tinted`, `themed`, `monochrome` or `glass`             |
| `files_style`     | `"standard"`   | How folders and file types are drawn: `standard` (on the tile) or `color`                  |
| `gradient`        | `true`         | Shades the tile lighter at the top, darker at the bottom                                   |
| `highlight`       | `true`         | A thin rim just inside the tile edge, lit at the top                                       |
| `shadow`          | `true`         | Tiles a little smaller over a soft shadow                                                 |
| `finish_strength` | `50.0`         | 0–100: how strong the gradient, rim and shadow are                                         |
| `small_sizes`     | `true`         | Also writes 16, 22 and 24 pixel panel icons                                                |
| `symbolic`        | `true`         | Also writes symbolic icons panels can recolor                                              |
| `folder_colors`   | `false`        | Also writes `folder-red`, `folder-blue`… variants                                         |
| `monograms`       | `true`         | An app with no icon drawn as its first letter                                              |

The Icons page in Studio → Themes has these settings and the actions:
generate and use it, apply it to GTK, Qt and KDE apps too, or follow your
desktop's icons again.

## Local command agent

`[launcher.agent]` is opt-in. `enabled = false`. `engine = "function-gemma"`
(or `"qwen"`). `debounce_ms = 180` (100–1000 ms). Studio → AI Shell Agent
shows these controls and manages the separately downloaded model files.
See [Local shell commands](command-agent.md).

### Motion and notification gestures

[Motion](motion.md) covers presets, accessibility and the `[motion.surfaces]`
playback speeds. Notification history supports horizontal swipe dismissal in
both its panel and sidebar card. Under `[notifications]`, `history_swipe`
defaults to `true`. `history_swipe_px` defaults to `120.0` logical pixels
(bounded to 40–240). Configure both under **Studio → Notifications → History**.
A swipe sends the same dismiss action as the card's close button.

[App themes](app-themes.md) documents the opt-in `cava`, `tmux`, `zellij` and
`spicetify` switches under `[integrations]`. All default to `false`.

### Imported app themes

`integrations.app_themes` holds opt-in `enabled` catalog IDs, `sources`,
user-authored `user` templates, `custom_colors` and `run_hooks`. Its `approved`
map records the reviewed revision and destinations for catalog entries.
Revision, command or destination changes require another review. All
applications start disabled. `run_hooks` controls commands for entries you
explicitly enable.
Installed templates follow palette and font changes without network access.
The default `sources` are the two catalogs built into Mandara; the file
writes them in the form older versions read (`kind = "index"` and
`"manifest"` at their old upstream addresses, which Mandara reads as the
built-in catalogs and never fetches), and Studio's Template sources shows
them as `kind = "builtin"`. A source you add is an HTTPS catalog
(`kind = "index"` or `"manifest"`).
See [App themes](app-themes.md#more-apps-and-your-own-templates) for the document
format and setup controls.

Studio and the shell merge changed fields when saving. A late edit to one
widget does not restore another widget that was removed. Reordering preserves
concurrent additions. Unrelated display and app preferences remain intact.
Display edits made in Studio and through commands share one Keep/Revert
transaction. Kept arrangements are remembered across shell restarts and
updates, and their separate compositor fragment does not enable management of
keybinds, input or layout.
MangoWM requires `width`, `height` and `refresh_mhz` together when saving a
resolution. Scale, position and rotation can be saved independently.

### Backups (`backups`)

The opt-in plugin's Settings stores these keys under `[plugins.settings.backups]`.
Locations start empty. Mandara never selects personal folders automatically.

| Key                  | Meaning                                                                                                | Default    |
| -------------------- | ------------------------------------------------------------------------------------------------------ | ---------- |
| `repository`         | Absolute local restic repository path                                                                  | empty      |
| `password_file`      | Path to an existing private password file owned by you (`0600`); its contents are not stored in config | empty      |
| `sources`            | Up to 32 absolute source-folder paths                                                                  | empty list |
| `snapshot_source`    | Existing Btrfs subvolume on the selected mount                                                         | empty      |
| `snapshot_directory` | Existing destination folder on that mount                                                              | empty      |
| `cleanup_age_days`   | Minimum cache-file age, 1–3650 days; separate from Trash previews                                      | 30         |

See [Backups and storage](backups.md) for the review, restore and maintenance
flows. [App permissions](app-permissions.md) uses Flatpak's personal override
files directly. It does not put passwords or application grants in Mandara's
TOML config.
