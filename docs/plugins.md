# Plugins

Everything in Mandara is a plugin. Bar items, panels, and sidebar cards all come from plugins.

You will meet two kinds. Mandara plugins are first-party: bundled with Mandara and updated when Mandara updates. Third-party plugins come from the marketplace, from a folder of your own, or from your distribution, and they run sandboxed.

Studio → Plugins is the storefront for both kinds. **Discover** opens on a featured hero over the plugins' cover art and curated shelves (Essentials, For your desk, Productivity, Media & capture, System tools, New & updated, Community picks), with one search box and filter chips. Every card carries a one-click **Get / On** button. Open a card for its product page: its art, what it may access, its settings, and where it fits in the bar and sidebar. **Installed**, **Updates**, **Community** (the GitHub marketplace), and **Develop** (the authoring handbook) sit beside Discover.

A few plugins keep data in memory while they are on, and the rules differ by plugin. Home Assistant and Phone Connect keep their data cached while enabled. Feeds keeps only unread counts in the bar, and loads its history while its panel is open. Reddit keeps posts and comments while its panel is open and for a minute and a half after it closes, and its pictures go as soon as it closes.

Switching a plugin off clears its snapshots, and a late refresh cannot bring them back. Article read history is the exception: it stays on disk. An explicit home or device action that is already running can finish, but disabling the plugin prevents any follow-up refresh.

<table>
<tr>
<td width="50%" valign="top"><img src="screenshots/studio-marketplace.webp" alt="Plugins → Discover filtered to Desktop widgets: Calendar card, Countdown, Desktop clocks, Desktop decorations, Desktop fun, Desktop info, Desktop productivity and Desktop shortcuts and you, each with its painted cover" width="100%"/><br/><sub><b>Discover</b>: the desktop widget plugins and their painted covers</sub></td>
<td width="50%" valign="top"><img src="screenshots/studio-plugin-detail.webp" alt="The Desktop clocks product page: its icon, info strip, painted cover, more like this and what it does" width="100%"/><br/><sub><b>Product page</b>: art, more like this, permissions and settings</sub></td>
</tr>
</table>

The 84 first-party plugins (47 of them ship switched off, marked _opt-in_):

| Plugin                        | What it does                                                                                                                                                                                                                                                                                                                                                                       |
| ----------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Session**                   | Power and session menu                                                                                                                                                                                                                                                                                                                                                             |
| **Launcher**                  | Application launcher (Super+Space)                                                                                                                                                                                                                                                                                                                                                 |
| **Workspaces**                | Tags / workspaces with their apps                                                                                                                                                                                                                                                                                                                                                  |
| **Taskbar**                   | Pinned and running apps in the bar, sharing pins with the dock; click to launch, focus or minimize, or middle-click for a new window. Its settings pick a tray of the dock's classic or liquid glass (with grain), the running mark, how the focused app stands out, app names, one button per app or per window, window counts and coral for apps asking for attention _(opt-in)_ |
| **Active window**             | Focused window title                                                                                                                                                                                                                                                                                                                                                               |
| **Clock**                     | Time, date and calendar                                                                                                                                                                                                                                                                                                                                                            |
| **Keyboard layout**           | The active keyboard layout; click to switch                                                                                                                                                                                                                                                                                                                                        |
| **Language**                  | Switch the interface language instantly                                                                                                                                                                                                                                                                                                                                            |
| **Media**                     | MPRIS now playing and controls                                                                                                                                                                                                                                                                                                                                                     |
| **Prayer times**              | Islamic daily prayer times and countdown _(opt-in)_                                                                                                                                                                                                                                                                                                                                |
| **Resources**                 | CPU, memory and disk usage                                                                                                                                                                                                                                                                                                                                                         |
| **Mini stats**                | CPU, memory, network, temperature and battery as compact numbers in the bar _(opt-in)_                                                                                                                                                                                                                                                                                             |
| **Process hunter**            | Find running processes by name or PID and end them                                                                                                                                                                                                                                                                                                                                 | _(opt-in)_ |
| **Backups**                   | Encrypted backup snapshots, native Btrfs snapshots and reviewed storage cleanup ([guide](backups.md)) _(opt-in)_                                                                                                                                                                                                                                                                   |
| **App permissions**           | Inspect Flatpak access and edit personal sandbox grants with backups and Undo ([guide](app-permissions.md)) _(opt-in)_                                                                                                                                                                                                                                                             |
| **Drives**                    | Mounted filesystems and removable drives: mount, unlock and safely remove                                                                                                                                                                                                                                                                                                          | _(opt-in)_ |
| **Containers**                | Docker and Podman containers: status, live usage, logs and controls                                                                                                                                                                                                                                                                                                                | _(opt-in)_ |
| **Services**                  | systemd units: failed alerts, start, stop, enable and journal                                                                                                                                                                                                                                                                                                                      | _(opt-in)_ |
| **Power**                     | Power profiles, battery health and charge history                                                                                                                                                                                                                                                                                                                                  |
| **Updates**                   | Pending package updates from pacman, the AUR, APT, DNF, Zypper and Flatpak                                                                                                                                                                                                                                                                                                         | _(opt-in)_ |
| **Network**                   | Wi-Fi and wired connectivity, with a switch per saved VPN                                                                                                                                                                                                                                                                                                                          |
| **Bluetooth**                 | Bluetooth devices                                                                                                                                                                                                                                                                                                                                                                  |
| **Audio**                     | Output/input selection, volume and microphone                                                                                                                                                                                                                                                                                                                                      |
| **Quick settings**            | Toggles for the sidebar, and an optional brightness chip for the bar                                                                                                                                                                                                                                                                                                               |
| **Brightness**                | One slider per display in the bar: this panel's backlight and every external monitor over DDC/CI, each with its own percentage; scroll the bar icon to dim everything, and the brightness keys, the OSD and this panel always agree                                                                                                                                                |
| **Screenshot**                | Region, window and screen capture, and screen recording (GPU Screen Recorder, wf-recorder or the built-in AV1 encoder) with pause, sound and recent recordings                                                                                                                                                                                                                     |
| **Clipboard**                 | Clipboard history sorted by kind, with collections                                                                                                                                                                                                                                                                                                                                 |
| **Main menu**                 | Right-click empty bar space                                                                                                                                                                                                                                                                                                                                                        |
| **Notifications**             | Notification center with history and do-not-disturb                                                                                                                                                                                                                                                                                                                                |
| **Privacy**                   | Shows when apps use your microphone, camera or screen                                                                                                                                                                                                                                                                                                                              | _(opt-in)_ |
| **To-do**                     | Tasks grouped into lists, for the sidebar and bar                                                                                                                                                                                                                                                                                                                                  | _(opt-in)_ |
| **Notes**                     | Markdown notes in topics, saved as .md files                                                                                                                                                                                                                                                                                                                                       | _(opt-in)_ |
| **Pomodoro**                  | Focus timer with breaks and session tracking                                                                                                                                                                                                                                                                                                                                       | _(opt-in)_ |
| **Weather**                   | Animated current conditions, hourly and 5-day forecast                                                                                                                                                                                                                                                                                                                             |
| **Wallpaper**                 | Wallpaper picker and desktop background                                                                                                                                                                                                                                                                                                                                            |
| **Wallpaper depth**           | Draws the wallpaper's subject over the desktop clock and widgets: hand-tuned, or with a small depth model downloaded on demand _(core)_                                                                                                                                                                                                                                            |
| **Wallhaven**                 | Search and download wallpapers from wallhaven.cc right in the wallpaper picker _(opt-in)_                                                                                                                                                                                                                                                                                          |
| **Wallpaper generator**       | Procedural wallpapers and seamless AV1 video loops at any size up to 8K: twelve styles, every variable adjustable, on a schedule if you want _(opt-in)_                                                                                                                                                                                                                            |
| **System tray**               | Status icons and menus of background apps                                                                                                                                                                                                                                                                                                                                          |
| **World clock**               | Cities around the world with daylight and a meeting planner                                                                                                                                                                                                                                                                                                                        | _(opt-in)_ |
| **Network speed**             | Live upload and download rates, public IP and a speed test                                                                                                                                                                                                                                                                                                                         | _(opt-in)_ |
| **Color picker**              | Pick colors from the screen, with formats, tonal ramps and contrast                                                                                                                                                                                                                                                                                                                | _(opt-in)_ |
| **Authenticator**             | Two-factor codes (TOTP / HOTP) stored in your keyring                                                                                                                                                                                                                                                                                                                              | _(opt-in)_ |
| **Soundscapes**               | Ambient sea, rain, wind, café, fire and noise — synthesized live                                                                                                                                                                                                                                                                                                                   | _(opt-in)_ |
| **Dock**                      | A macOS-style dock: pinned, running and recent apps, stacks and the Trash, with magnification and auto-hide _(opt-in)_                                                                                                                                                                                                                                                             |
| **App installer**             | Install apps by dropping AppImages, Flatpaks, archives or packages on the dock or Studio                                                                                                                                                                                                                                                                                           | _(opt-in)_ |
| **Screen time**               | How long you spend in each app, per day, with limits _(opt-in)_                                                                                                                                                                                                                                                                                                                    |
| **Cursor themes**             | Install, preview and apply cursor themes, live, with size and hiding options _(opt-in)_                                                                                                                                                                                                                                                                                            |
| **Icon themes**               | Install, preview and apply icon themes, live, from a curated gallery or your own files _(opt-in)_                                                                                                                                                                                                                                                                                  |
| **Boot look**                 | Restyle the boot menu (GRUB, Limine, rEFInd) and the boot splash (Plymouth) with popular themes or your own SVG or picture: a plan first, your approval, backups, the tools' own checkers and one-step restore ([Boot look](boot-look.md)) _(opt-in)_                                                                                                                              |
| **Sound themes**              | Install, preview and apply desktop sound themes for Mandara's own sounds and your apps _(opt-in)_                                                                                                                                                                                                                                                                                  |
| **Shortcuts cheatsheet**      | Every keyboard shortcut, Mandara's and your compositor's, in one searchable sheet (`mandara msg keybinds toggle`) _(opt-in)_                                                                                                                                                                                                                                                       |
| **Task progress**             | A bar ring that scripts, long builds and AI agents report progress to (`mandara msg progress set build 40%`) _(opt-in)_                                                                                                                                                                                                                                                            |
| **Eye breaks**                | Gentle 20-20-20 reminders that count only active time and wait while a fullscreen app has focus _(opt-in)_                                                                                                                                                                                                                                                                         |
| **Presentation mode**         | One switch for talks and screen sharing: do not disturb, keep awake and hidden desktop widgets, all put back afterwards _(opt-in)_                                                                                                                                                                                                                                                 |
| **Translator**                | Translate text with DeepL or your own LibreTranslate server; it translates once you stop typing and Enter pastes the result into the window you came from _(opt-in)_                                                                                                                                                                                                               |
| **Phone Connect**             | Paired KDE Connect devices: battery, ring, ping and explicitly send clipboard text _(opt-in)_                                                                                                                                                                                                                                                                                      |
| **Feeds**                     | A reader for RSS, Atom and JSON feeds: one timeline, folders, saved articles, search, a clean reader view, starter feeds and OPML, and a sidebar card with your newest unread articles _(opt-in)_                                                                                                                                                                                  |
| **Stash**                     | Floating shelves you drop anything onto (files, folders, pictures, text, links, any data) and drag back out into any app; summoned by shaking the pointer, an edge catcher, the bar item, a keybind or `mandara msg stash new`; kept across restarts _(opt-in)_                                                                                                                    |
| **Reddit**                    | Browse your communities, posts and comment threads in a panel (cards, compact or grid) and a sidebar card: limited mode on Reddit's public feeds out of the box, full mode with your own installed-app client id; NSFW hidden and spoilers covered by default _(opt-in)_                                                                                                           |
| **Home Assistant**            | Your real home states and favourites, with controls for lights, switches, fans, scenes, scripts and buttons _(opt-in)_                                                                                                                                                                                                                                                             |
| **Share to phone**            | Clipboard text, a screenshot or a file, served once on your network behind a QR code _(opt-in)_                                                                                                                                                                                                                                                                                    |
| **Tailscale**                 | Your tailnet: this device, peers, direct or relayed paths, exit nodes, connect and disconnect _(opt-in)_                                                                                                                                                                                                                                                                           |
| **Uptime monitor**            | Watches your sites and services (HTTP or TCP) and tells you when one goes down _(opt-in)_                                                                                                                                                                                                                                                                                          |
| **Local AI**                  | Streaming chat with local servers and AnythingLLM workspaces, plus Ollama memory and model controls ([setup](local-ai.md)) _(opt-in)_                                                                                                                                                                                                                                              |
| **Listening ports**           | Which apps listen on which ports, who can reach them, open in the browser or end them _(opt-in)_                                                                                                                                                                                                                                                                                   |
| **Git repositories**          | Your local repositories: branch, uncommitted changes and unpushed commits, with a terminal a click away _(opt-in)_                                                                                                                                                                                                                                                                 |
| **CI status**                 | GitHub Actions runs of your repositories, with a notification when a run finishes _(opt-in)_                                                                                                                                                                                                                                                                                       |
| **OpenCode Go**               | How much of your OpenCode Go plan is spent: the 5-hour, weekly and monthly meters with reset countdowns and the headroom left per day _(opt-in)_                                                                                                                                                                                                                                   |
| **Crash reports**             | Apps that crashed this week (systemd-coredump), with the report and a debugger a click away _(opt-in)_                                                                                                                                                                                                                                                                             |
| **Desktop clocks**            | Hero clocks on the desktop: analog and cookie dials, stacked cards, dot matrix, digit boxes, a slanted HUD, your own text lines, orbits, day and year progress, and the depth clock                                                                                                                                                                                                |
| **System monitor**            | Live readings on the desktop as a column with graphs, ring or wavy gauges, segmented meters, tall bars or thermal arcs                                                                                                                                                                                                                                                             |
| **Desktop decorations**       | Text and shapes on the desktop: lines of type, vertical poems, discs, stripes, waves and frames                                                                                                                                                                                                                                                                                    |
| **Desktop visualizers**       | Audio visualizers on the desktop (bars, a mirrored strip, a wave, a ring or an LED meter), even behind the wallpaper's subject                                                                                                                                                                                                                                                     |
| **Now playing card**          | Album art, progress and synced lyrics on the desktop while music plays, plus a turning record, a pocket player, a shaped or halftone cover, a side pill and lyrics                                                                                                                                                                                                                 |
| **Calendar card**             | This month on the desktop, with your events, plus a painted month, a week strip, what's coming up and a date tile                                                                                                                                                                                                                                                                  |
| **Desktop weather**           | The weather and the days ahead on the desktop, a sentence about the sky, a disc and an hourly curve                                                                                                                                                                                                                                                                                |
| **Desktop world clock**       | The time in other cities on the desktop                                                                                                                                                                                                                                                                                                                                            |
| **Countdown**                 | Days until (or since) a date, on the desktop                                                                                                                                                                                                                                                                                                                                       |
| **Desktop productivity**      | Your to-dos, a sticky note, the focus timer, a quote and notebook tabs on the desktop; tick tasks and run the timer right there                                                                                                                                                                                                                                                    |
| **Desktop sky**               | The sun's arc from sunrise to sunset, tonight's moon and a globe lit where the sun is now                                                                                                                                                                                                                                                                                          |
| **Desktop shortcuts and you** | A profile card, launch tiles for apps, folders and links, quick toggles, volume and brightness sliders and your theme's palette                                                                                                                                                                                                                                                    |
| **Desktop fun**               | A little cat, soap bubbles, a photo frame and stickers on the desktop                                                                                                                                                                                                                                                                                                              |
| **Desktop info**              | A machine card, screen time, the next prayer, a search field, an "at a glance" line, your GitHub year, exchange rates, AI usage and your Steam games (the online ones fetch only once you switch that on)                                                                                                                                                                          |

See [Connected plugins](integrations.md) for setup, API keys and privacy.

The desktop widget plugins draw nothing until you place one of their
widgets (Studio → Desktop → Widgets, or right-click the desktop → Add
widget); switching one off hides its widgets until you switch it back on.
Each has its own logo and a painted store cover; screenshots of the
widgets themselves are in [Your desktop](desktop.md#desktop-widgets).

**Sidebar cards** come from Quick settings, Weather, Notifications, Media,
Audio, Resources, To-do, Notes, Pomodoro, Prayer times, Feeds and Reddit
(and any third-party plugin).
Every one of them is in Studio → Bars → Sidebars → **Tabs** → _Add a widget_,
under _Add to sidebar_ on its page in Studio → Plugins, and in
`mandara msg sidebar tab widget add <tab> <id>`. Placing a card switches its
plugin on; switching a plugin off hides its card, which stays on its tab
and comes back when you switch the plugin on again. Switching a plugin on
by itself doesn't add its card to a tab, so you choose where it goes.

Every Mandara plugin can be **switched off**, which stops everything it
runs (bar item, sidebar card, launcher entries and any background polling),
or **removed**: taken out of the bar and sidebar and parked under
_Studio → Plugins → Removed Mandara plugins_ until you restore it to where it
was (`mandara msg plugins disable|enable|remove|restore <id>`). The
launcher, session menu, main menu and wallpaper depth are core and stay on
(the depth effect itself has its own switch in Studio → Wallpaper).

Mandara is **composable, not minimal**: a fresh install turns on a calm,
complete desktop (workspaces, active window, clock, keyboard layout and
language, network, Bluetooth, audio, tray, notifications, power, resources,
quick settings, media, weather, wallpaper, screenshot and clipboard, plus
the core launcher, session and main menus) and everything else ships
switched off: the dock, mini stats, screen time, prayer times, the wallpaper
generator, Wallhaven, cursor themes, icon themes, Boot look, containers, services, drives, updates,
the process hunter, the authenticator, soundscapes, world clock, network
speed, the color picker, Pomodoro, notes, to-do, privacy, the app
installer, the shortcuts cheatsheet, task progress, eye breaks,
presentation mode, share to phone, Tailscale, the uptime monitor, local
AI, listening ports, Git repositories, CI status, OpenCode Go usage, crash reports, Reddit and Stash.
Turn any of them on in Studio → Plugins or with
`mandara msg plugins enable <id>`. **Upgrading from 0.1 changes nothing you
had:** a config written before these defaults keeps every plugin it had on
(the upgrade writes them into `[plugins] enabled`), Wallhaven stays on if it
was, and cursor themes stay on if you had picked a cursor.

## Live bar chips

Some bar items can be a small live chip instead of a button that only
opens a panel. Pick the look under _In the bar_ in the plugin's settings
(Studio → Plugins → the plugin → Settings), or with
`mandara msg bar display <plugin> <look>`. A click still opens the panel,
and every plugin keeps its classic look until you pick another one.

| Plugin        | Looks                                                                                                                                                                                                                                                                                | Chip options                                                          |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------- |
| Resources     | `rings` (the classic two rings with percentages), `icon`, `numbers` (CPU and RAM labels with their percentages), `sparkline` (a small live graph beside each percentage), `chart` (one inline area chart of the last 30 samples, CPU filled and memory as a line, with both figures) | _Readings_: CPU, memory or both; _Chip refresh every_: 0.5–10 s (1 s) |
| Notifications | `icon` (the classic bell and badge), `latest` (the bell, the latest notification's app and summary, and the count: unread ones in the accent, otherwise how many are kept)                                                                                                           | _Text width_                                                          |
| Network       | `icon` (classic), `name` (the network's name), `signal` (Wi-Fi signal bars and strength), `both` (name and strength)                                                                                                                                                                 | _Text width_                                                          |
| Bluetooth     | `icon` (the classic icon and count), `name` (the connected device, or how many are connected), `battery` (its name and battery ring)                                                                                                                                                 | _Text width_                                                          |

Two items that often have nothing to say can stand down instead of showing
nothing useful: _Hide when empty_ leaves the bell out of the bar while no
notification is kept (the moon of Do not disturb keeps it), and _Hide when
charged_ leaves the battery out while it does nothing: plugged in and
neither charging nor discharging (full, or held at a charge limit). Both
are off until you turn them on, and they hide the item, never the panel.

Chips are content only: the bar's own capsules, tiles and shapes go under
them, so they fit every bar style, in light and dark. Figures use tabular
numerals in fixed-width slots, so nothing shifts as values change; graphs
and figures read left to right in right-to-left languages too. A side bar
has no room for text, so it keeps each plugin's classic look there.

They cost nothing while hidden. The Notifications, Network and Bluetooth
chips redraw only when their service reports a change. The Resources
chips reuse the shell's CPU and memory sampler: while a Numbers or
Sparkline chip is drawn on a bar that shows, the sampler runs at the
chip's own refresh; when the bar slides away or the chip goes, it falls
back to the panel's _Refresh every_ within a few samples. The Icon look
doesn't redraw on samples at all. Media, Audio and Power already show
their track, volume and charge beside the icon (`bar_title`, `bar_level`,
`bar_percent`).

## Icon themes

An opt-in gallery of the fifty most popular open-source icon themes
(Studio → Themes → Icons, `mandara studio themes/icons`, or
`mandara msg plugins enable icon-themes`). While it is off the tab shows
what it would do and one button to switch it on, and Mandara changes no
icon setting anywhere.

- **The catalog** ranks themes by their GitHub stars and lists only those
  that install by copying ready-made folders out of one pinned archive
  from the project's own repository: Papirus, WhiteSur, La Capitaine, Tela,
  Flat Remix, Paper, Candy, Colloid, MoreWaita, Arc, Kora, Qogir, Gruvbox
  Plus, Numix, Zafiro, Obsidian, Pop, Mint-Y and more, each with its
  author, licence (all allow redistribution), style and light / dark
  variants. Nothing is bundled: a theme downloads when you pick it, over
  HTTPS, with a size cap, progress and Cancel, and is kept only when its
  SHA-256 matches the one pinned in Mandara.
- **Installing** unpacks only the folders the variant needs (with pure-Rust
  readers that refuse absolute paths, `..`, devices and links leaving the
  theme, and cap the size and file count), checks each `index.theme` (a
  name, icon folders that exist and hold icons, `Inherits=` naming themes),
  removes executable bits, scripts and repository files, and moves the
  theme into `~/.local/share/icons`. A variant that links into a sibling
  (`Papirus-Dark` into `Papirus`) brings it along. Install scripts that come
  with a theme are never run. `gtk-update-icon-cache` runs when it is
  installed.
- **Your own icon sets**: install from an archive or a folder you pick, or
  from an `https://` link. There is no known checksum for those, so a link
  is marked _unverified_ and Studio asks before downloading it.
- **Applying** sets Mandara's own icons (launcher, dock, tray) and the
  desktop's: `gsettings` (`org.gnome.desktop.interface icon-theme`), GTK 3
  and 4 `settings.ini`, `kdeglobals` and qt5ct / qt6ct when you use them,
  one key at a time. _Follow your desktop_ puts back exactly what was
  there, unless you changed it since.
- **Removing** deletes only what Mandara installed (recorded in
  `~/.local/share/mandara/icon-themes.json`); themes from packages or your
  own folders are listed under _Also installed_ and stay.

`mandara msg icons list|install|apply|remove|import` scripts all of it.

## Stash: floating shelves

**Stash** (opt-in: Studio → Plugins, or `mandara msg plugins enable stash`)
gives you shelves: small glass cards that float above your windows, wherever
you summon them, and hold whatever you drop on them until you drag it out
again. Use one to carry a file between two folders, to gather pictures and
links for a message, or to park a snippet of text while you switch apps.

A shake or drag reaching an edge opens just the drop zone, without a shelf
frame or title bar. Once something lands, the shelf's controls appear.
Shelves opened from the bar, tray, a shortcut or `stash new` keep their usual
controls, including when empty.

- **Anything goes in.** Files and folders are kept by reference (the shelf
  holds where they are, not a copy). A picture dragged from a browser is
  saved into the stash; if a page offers only the picture's link, the shelf
  keeps the link and its menu's _Fetch the picture_ downloads it on your
  click (HTTPS only, at most 32 MiB). Text keeps its formatting as HTML
  beside it, links keep their titles, and any other data is kept with its
  type. Switch on _Copy dropped picture files_ to copy pictures dropped as
  files too.
- **Everything comes back out.** Drag a tile (or a selection, or the count
  badge for the whole shelf) into any app: files go as files, pictures as
  pictures and files, text as text and HTML, links as links. A tile's menu
  opens, shows in its folder, copies, previews (_Quick look_, also Space or
  holding the pointer still on a tile) and removes. Items stay on the shelf
  after a drag unless you switch on _Move items out_ in its menu.
- **Shelves stay until you close them.** Drag one by its top edge anywhere,
  to any display; it settles against an edge it lands near. Resize it from
  its corner, switch between a grid, a list and a fanned stack, minimize it
  to the bar item and/or the tray, and close it (closing one that holds
  items asks first; _Empty & close_ deletes what it kept). Shelves and their
  items come back after a restart, and a closed shelf can be reopened with
  `mandara msg stash restore` until the cache limit clears it.

**Summoning a shelf.** Wayland shows an app the pointer only while it is
over that app's own surfaces, and Mandara never reads your input devices,
so:

- **Shake** the pointer quickly from side to side while dragging or holding a
  mouse button over the desktop, the bar, the dock, a panel, the sidebar or a
  shelf: a shelf opens under it. Bare pointer motion or shaking over another
  app's window does nothing. Sensitivity (or off) is in the plugin's settings.
- **Edge catchers** (off by default) are thin strips along the screen edges
  you choose: a drag that reaches one springs a shelf open there, and the
  drop lands in it (if the drag goes elsewhere, the empty shelf goes
  away). A strip also takes clicks, so it is only allowed on an edge that
  nothing else uses: Studio names what does (the bar, the sidebar's
  open-on-hover edge, the launcher or power-menu edge, a side bar, the
  dock) and offers to switch it off or move it first, and later turning on
  something that wants an edge with a catcher asks which one keeps it.
  Catchers leave a gap at hot corners and between displays, and step aside
  for fullscreen windows.
- **The bar item** (click or right-click: show or hide the shelf; drop on it:
  into the shelf), the tray, a keybind (Studio → Keyboard shortcuts → _New
  shelf_), and `mandara msg stash new`.

This works the same on every supported compositor, as it uses only layer
surfaces and the standard drag and drop.

**Commands:** `stash` (state, including each edge catcher and what blocks
it), `stash new [x y [output]]`, `stash list`, `stash show|hide [id|last|all]`,
`stash close [id|last|all] [--empty]`, `stash clear`, `stash restore [id]` and
`stash add [shelf] <path|https://…|text:…>…`.

**Memory.** Nothing runs while Stash is off, and nothing polls while it is
on: the shake detector reads pointer events Mandara already gets. Tile
pictures are decoded off the UI thread at the size they are drawn and kept
in a small cache that a minimized or closed shelf gives back. Files the
stash keeps live in `~/.cache/mandara/stash/`; the shelves themselves in
`~/.local/state/mandara/stash.json`. The cache limit (1 GiB by default)
removes what closed shelves kept, oldest first; it never removes items of
open shelves without asking.

## Prayer times

The opt-in Prayer times plugin shows the Islamic daily prayer times, the next prayer and the time to it, in the bar, the sidebar or on the desktop.

- **Its own language.** It has a _Language_ setting in Studio → Plugins
  (`language`: _Follow Mandara_, or one of Mandara's twenty-one languages;
  `mandara msg prayer language ar`). Its panel, bar item, sidebar card and
  desktop widgets, the prayer names it shows, and its reading direction
  (Arabic reads right to left) follow it, while the rest of the shell keeps
  its own.
- **A peek.** _Previous_ / _Next_ under today's times shows another day
  without changing anything; _Back to today_ returns, and a peek is
  forgotten when the shell restarts (`mandara msg prayer peek`).

**The adhan.** Prayer times can play the call to prayer at each of the
five prayers (Studio → Plugins → Prayer times → _Adhan at prayer times_,
off by default). Nothing ships with Mandara: turning it on downloads the
recording once into `~/.local/share/mandara/prayer/adhan/` (about 1.8 MB,
with progress and _Try again_); turning it off keeps it, and _Remove_
(`mandara msg prayer adhan remove`) deletes it. It plays on its own stream
at the system volume, once per prayer and only on time (a prayer missed
while the computer slept is never played late), stays silent during do
not disturb and presentation mode, and stops from its notification, the
panel or `mandara msg prayer adhan stop`. The recording is
["Beautiful adhan"](https://commons.wikimedia.org/wiki/File:Beautiful_adhan.ogg)
by Adam-synagda, released into the public domain (CC0 1.0) on Wikimedia
Commons, fetched as Commons' MP3 rendering; the same recording plays at
Fajr.

## Sound themes

_Opt-in_ (`sound-themes`). Studio → Themes → **Sounds**
(`mandara studio themes/sounds`). Switched off, the tab still shows the
plugin with what it touches and an _Enable_ button, and Mandara installs
nothing and leaves the desktop's sound settings alone.

- **Your sound theme**: the theme playing now, Mandara's shell-sound
  settings (on, volume, quiet in do not disturb, quiet while media plays,
  _Apply to apps_) and every event with its switch, the file the theme
  plays for it (or _Silent in this theme_) and a test button: notifications
  (normal, critical, low), volume and brightness ticks, screenshots, the
  charger and low battery, drives plugged in or removed, emptying the
  Trash, an install finishing, logging in and locking.
- **The gallery**: freedesktop, Ocean (Plasma 6), Oxygen, Ubuntu,
  elementary, COSMIC, Deepin and Materia, plus every theme already
  installed on the system or by you. Each card shows its origin, author and
  licence, three sounds to try with a level outline that plays along, and
  one action: _Get_ (the pinned upstream release, checked against its
  SHA-256) → _Apply_ → _Active_; _Remove_ deletes only what Mandara
  installed. Search and the _All / Installed / To get_ chips narrow it.
- **Your own**: install a folder or an archive (`.tar.gz`, `.tar.xz`,
  `.tar.bz2`, `.tar.zst`, `.zip`) through the desktop's file picker, or an
  `https://` link. Links aren't pinned, so Studio asks before installing
  one. Only sounds, `index.theme` and licence files are kept, archives are
  unpacked with pure-Rust readers that refuse unsafe paths, and nothing in
  them runs.
- **Mandara's own sounds** follow the applied theme, with `Inherits=` and
  the freedesktop fallback. Do not disturb silences the sounds that come
  unasked (devices, the charger, logging in, locking, installs) and keeps
  the ones you cause (volume, screenshots, the Trash) and battery alerts.
  Sounds play from the sound server's sample cache; the worker that plays
  them keeps the 12 most recent ready and ends 30 s after the last one,
  taking them out of the server. On FreeBSD without a sound server they go
  straight to `/dev/dsp`, opened only for each sound.
- **Apply to apps** (on by default) also sets the theme in GTK's
  `org.gnome.desktop.sound theme-name` (through `gsettings`), in
  `~/.config/gtk-3.0` and `gtk-4.0/settings.ini` when they exist, and in
  `~/.config/kdeglobals` `[Sounds] Theme=` (when it exists or Plasma runs),
  which KWin and Plasma's notifications play from. Mandara records the
  values it replaces and puts them back when you pick _Your desktop's_,
  switch _Apply to apps_ off or turn the plugin off. Other compositors play
  no sounds of their own.
- Themes install to `~/.local/share/sounds`; system themes are read from
  `/usr/local/share/sounds` (FreeBSD ports) and `/usr/share/sounds`.
- Commands: `mandara msg sound list|install|apply|remove|import|play`
  (see [commands](commands.md)).

## Wallpaper depth

The depth clock's subject (the part of your wallpaper drawn _over_ the
clock and the widgets behind it) comes from the core **Wallpaper depth**
plugin, in one of two modes (Studio → Wallpaper → Depth clock, or
`[wallpaper.depth] mode`):

- **Hand-tuned** (the default): Mandara's own sky / subject finder, pure
  Rust, no download. It is conservative and skips wallpapers it isn't sure
  about.
- **Model**: [Depth Anything V2 Small](https://huggingface.co/onnx-community/depth-anything-v2-small)
  (Apache-2.0), a 27 MB quantized ONNX file run by the pure-Rust `tract`
  engine. It is downloaded once, checksum-verified, into
  `~/.local/share/mandara/models/` when you pick this mode (or press
  Download, or run `mandara msg depth download`); the binary never ships
  it. It orders the whole picture from far to near, so it also lets you
  choose how deep the clock sits: automatically per wallpaper (where the
  far backdrop ends), or with the **Clock depth** slider.

Picking one turns the other off. A mask you make yourself
(`~/.local/share/mandara/depth_masks/<wallpaper name>.png`) wins over both.
**Place the clock** (`mandara msg depth place-clock`) moves the clock to
where the subject rises into its digits.

The model never runs inside the shell. For each new wallpaper the shell
starts a short-lived helper (`mandara depth-worker`) at idle priority
(`SCHED_IDLE`, nice 19), single-threaded, with a 1 GiB data cap, a 45 s
CPU budget for the model run, a 60 s CPU cap and a 5-minute wall-clock
limit (at idle priority a busy machine only stretches the run); it runs once on a
518 × 518 downscale, writes a small depth map to
`~/.cache/mandara/depth_masks/` and exits, so its memory goes back to the
system at once. Masks and depth maps are reused until the wallpaper file
changes; nothing runs at idle and nothing polls. Measurements are in
[performance](performance.md#wallpaper-depth-model).

## The plugin system

- **Written in Rust, run as WebAssembly.** Third-party plugins compile to a
  WebAssembly component (`wasm32-wasip2`) against a small WIT contract and
  run inside `wasmtime`.
- **Sandboxed.** No files, no network, no environment and no subprocesses.
  Each call has a time budget (100 ms, 1 s for `init`), a plugin can't
  block or sleep, its memory is capped at 64 MiB and its views are capped
  in size. A plugin that traps or crosses a limit is switched off; the
  shell keeps running.
- **Native look for free.** A plugin returns a declarative view tree and
  Mandara draws it with the current theme in every palette, light or dark,
  right to left in Arabic, with rich controls: text fields, switches,
  sliders, segmented controls, grouped sections, grids, virtual lists,
  images and charts.
- **Deeply integrated, on your terms.** Plugins can add tabs to
  Studio's Themes, Bars, Desktop and Wallpaper pages, offer launcher
  results and commands (`mandara msg plugins run`, shortcuts, hooks,
  skills, agents), keep private storage and use timers. Media, wallpapers,
  folders you choose, windows, workspaces, system load, the clipboard,
  notifications, on-screen displays, desktop events, other plugins, live
  wallpapers and a web address are each a permission you switch on in
  Studio → Plugins → the plugin → Permissions and can switch off at any
  moment. Reading the clipboard, opening a page, setting a wallpaper,
  starting a live wallpaper and closing a window only work right after you
  click or type in the plugin.
- **Settings.** A plugin declares its settings in `plugin.toml`, and Studio
  builds its settings modal from them. The older `commands` permission
  lets it use Mandara's interface (open panels, control media and volume,
  post notifications, add notes and to-dos), never commands that run
  programs or change settings.
- **Links.** Every third-party plugin page and store card shows "Source
  code" and "Report an issue".
- **Live.** Drop a folder in, rebuild, edit a translation or delete it, and
  Mandara reloads it within about half a second.
- **Translated.** Plugins ship their own locale files; the shell picks the
  right language and translates their views.

## Shipping a plugin

There are two ways to get a plugin to people.

**1. The marketplace (GitHub).** There is no account, server or review queue:

1. Put the plugin in a **public GitHub repository**.
2. Add the repository topic **`mandara-plugin`** (repository → About → ⚙ →
   Topics). That topic is the only thing the marketplace searches for.
3. Publish a **release** with one asset named **`<id>.mandara.tar.gz`**: a
   folder holding `plugin.toml`, `plugin.wasm` and, optionally, `locales/`, `assets/`,
   `icon.png` and `cover.png`.

If the store policy permits it, your plugin is listed in **Studio → Plugins → Community**
(and Discover's _Community picks_), ranked by stars, as soon as GitHub's search picks up the topic.
One click installs it, switches it on and loads it live; updating and
removing are one click too. Forks and pre-release-only repositories count,
and the archive may hold the plugin folder or just its files. Archives are
checked before anything is unpacked: they must match the release's
`SHA256SUMS` when it publishes one, with no paths outside the plugin
folder, no links or device files, at most 64 MB, and the id comes from
`plugin.toml`. A plugin stays with the repository it came from: if that
repository is renamed or handed to another owner, Mandara won't follow it.
Every release then passes a compliance check in the sandbox (well under a
second): a broken, malicious or placeholder one doesn't install, and Studio
marks that version with the reason while still letting you install it
anyway. Run it before you publish with `mandara msg plugins vet <dir>`
([PLUGINS.md](../PLUGINS.md#before-you-publish-compliance-check)).

Community listings also follow the maintained
[store policy](https://github.com/theHamdiz/mandara-store-policy). Rules can
hide an account's plugins or one repository, and can block new installs
and updates. These rules update independently of Mandara releases. They
also apply to direct repository installs and cached update plans;
**Install anyway** only overrides a release's compliance warning.
Installed plugins keep running, and built-in plugins and local folders
are unaffected.

The policy is checked on community browsing and before installs and
updates, with up to a minute of caching and no background polling. If
verification fails, Mandara keeps its last valid rules; after 24 hours
without verification, installs and updates pause. The same limits apply when
another process holds the refresh lock too long; using the cache does not
renew its verification time. If it has never loaded
a valid policy, community browsing pauses too. An empty policy is valid
and allows all repositories. See [Store moderation](../PLUGINS.md#store-moderation)
for the format and cache behavior.

**2. A local folder.** Copy the plugin folder onto the machine:

| Folder                                                    | For                                                    | Starts                  |
| --------------------------------------------------------- | ------------------------------------------------------ | ----------------------- |
| `~/.local/share/mandara/plugins-dev/<id>/`                | plugins you are writing                                | enabled                 |
| `~/.local/share/mandara/plugins/<id>/`                    | plugins you install by hand (and marketplace installs) | off until you enable it |
| `/usr/share/mandara/plugins/<id>/` (any `$XDG_DATA_DIRS`) | distribution packages                                  | off until you enable it |

It appears in Studio → Plugins within a second, no restart needed.
Studio → Plugins → **Develop** shows these folders resolved on your system,
the format and contract of your build, and a **Validate** list explaining
exactly why a plugin didn't load.

→ **[The plugin guide](../PLUGINS.md)**: quick start, the WIT API, views,
settings, translations and a GitHub Actions release workflow.
