# Your desktop: bar, looks and widgets

How Mandara looks and feels, and how much of it you can shape. Almost everything on this page is a setting, and most settings apply the moment you change them.

<p align="center">
  <img src="screenshots/hero-light.webp" alt="The same Mandara desktop in light mode, over dunes at dawn: the stacked-digits clock, the taped to-do list, two sticky notes, the month calendar and the agenda" width="100%"/>
  <br/>
  <sub>The demo desktop in light mode (<code>mandara msg theme mode light</code>).</sub>
</p>

## Shape it your way

Start with one dial. Corner roundness scales every radius in the shell, from the bar and panels to cards, chips, the launcher, on-screen displays, and the dock. Nested corners stay concentric, and open panels update live while you drag it.

The bar itself comes in several shapes. You can have an edge frame, flush or floating, glass pills, an island, a 24 px hairline dense with live stats, a single micro pill, a notch hanging from the top edge on curved shoulders, or a slim side bar on the left or right edge with an optional screen frame. Panels open sideways from a side bar.

Each style carries its own radius, item padding and spacing, separators, and capsules. Capsules can be soft, card-toned, or accent coloured, with an optional outline. You also set centre-group alignment, accent tint, glass rim, shadow, text and icon size, text weight, and a hover highlight you can switch off. Keep extra space between the bar and your windows if you like room to breathe. Right-click, middle-click, and scrolling on empty bar space are yours to assign too: the main menu or the desktop menu, any hot-corner action, and workspaces or volume. `mandara msg bar hide`, `show`, and `toggle` put the bar away until you want it back.
Right-clicking empty bar space opens your shortcuts menu (configurable in Bars → Right-click), and the bar’s edges can each hold a hover menu that opens from that edge. A pill per bar item can be switched on for one item alone without turning capsules on for the whole group, and a profile switcher can live behind the user chip.

### Bar presets

Studio → Bars → Bar offers 19 presets. Nine named styles reshape the whole bar:

- **Expressive:** a tall bottom bar inside a frame round the screen, joined to a rail on the left. Round accent buttons, tonal tiles for the widgets, and scalloped badges down the rail.
- **Tile dock:** one floating island of large squircle tiles at the bottom.
- **Rail:** a wide left rail of flower-shaped buttons inside a screen frame.
- **Segmented:** no bar at all, just rows of connected tiles under the top edge.
- **System monitor:** a dense status line along the bottom. Every reading sits on a square-cornered stat block, with meters and rates in the middle, in your monospace font.
- **Stanley Bridge:** Tile dock split into three floating docks of tertiary squircles spanning the bottom.
- **Pharos Beam:** a narrow lantern of tonal tiles and scalloped accent buttons hanging from the top edge.
- **Raml Tram:** one line of flower stops along the top and down the left edge. A top bar joined to a rail.
- **Taskbar:** a full-width bottom bar with the launcher and pinned and running apps centred, and a stacked clock on the right.

The other ten presets are Classic, Notch, Glass pills, Dynamic island, Minimal, Productive, Hairline, Micro pill, Side bar, and Dock.

The bar preset thumbnails show the real proportions of the centred layouts. Micro pill uses a shorter bar with tighter spacing and no empty side-group gaps. Dynamic island keeps a taller shared island with roomier groups.

The two styles with a rail run workspaces down the rail instead of on the bar, and seat the launcher in the corner where bar meets rail. Pick a style while keeping your items, and Mandara fits them to it. Pick the next preset and it gives them back. Items the rail shows leave the bar, and System monitor brings its stat blocks, meters, and rates with their plugins switched on.

In every style, workspace and tag buttons take the bar's own shapes and show the icon of the app on each tag. A count, unread notifications or pending updates for example, rides on its item's shape and reads 99+ past 99. Everything is built from settings you can keep tuning: items as capsules, tiles, squircles, or connected groups; icon items as circles or Material 3 Expressive cookies, clovers, flowers, and bursts in the accent or tertiary tone; the items' inset from the bar's edges; and a screen frame round a top or bottom bar. Panels still pour out of the bar and morph back into the item they came from.

`mandara msg bar style expressive` scripts a style change. Each side bar can take a style of its own too, in Studio → Bars → Sidebars or with `mandara msg side-bar style right tile-dock`, so a rail of squircle tiles can sit beside a bar of connected groups.

### Bar items

Workspace pills can show numbers, short names, or dots, with or without app icons, and empty ones can hide. The active window shows as its app, its title, or both, up to a width you pick. Volume and battery can include their numbers or leave them off. The track shows as a title or just the music icon, and can hide while paused.

The bar's three groups never overlap. A group gets the room up to its neighbour, a long window title ends in an ellipsis there, and on a very narrow bar the items nearest the middle make way first.

### Side bars

Choose Side bar for the left or right edge in Studio → Bars → Sidebars, then fill its top, middle, and bottom groups with any plugins. Their panels pour out sideways.

By default the top bar and both side bars join into one frame with curved corners. Or let them float apart as glass pills, an island, or a slab with their own opacity, accent tint, frosted glass, rim light, and shadow. Pin each side so windows tile beside it, or let it slide away until your pointer rests on its edge. Width, item size, padding, spacing, style, corners, curves, the middle group's place, and an accent colour per side are all yours. Each edge holds a side bar, the sidebar, or nothing, and the same tab sets up both.

[Details](configuration.md#side-bars-side_bars)

### Sidebars and panels

A flush sidebar takes the bar's material and meets it with the same concave curves. It hangs from the edge frame, turns the hairline's accent line down its edge, merges into the notch, and continues a side bar's strip. Beside floating styles, it floats too.

Drop-down panels get their own width, maximum height, padding, gap to the bar, anchoring, opacity, and shadow. The open animation can morph, fade and slide, or do nothing, and each panel has its own spring. The sidebar and the power dock sit flush or float, with their own radius, card styling, header layout, and tab position.

<table>
<tr>
<td width="50%" valign="top"><img src="screenshots/bar-notch-sidebar.webp" alt="The notch bar with a flush sidebar that merges into it on curved joins" width="100%"/><br/><sub><b>Notch</b>: the flush sidebar merges into it</sub></td>
<td width="50%" valign="top"><img src="screenshots/bar-edge-sidebar.webp" alt="The edge frame bar with a flush sidebar hanging from it" width="100%"/><br/><sub><b>Edge frame</b>: the sidebar hangs from the frame</sub></td>
</tr>
</table>

### The main menu

Right-click empty bar space for the main menu.

<p align="center">
  <img src="screenshots/main-menu.webp" alt="The main menu: a side rail, the demo user, the track playing, the time and weather, quick toggles and the volume" width="60%"/>
  <br/>
  <sub>Right-click empty bar space for the <b>main menu</b>.</sub>
</p>

The rail on its side switches the menu's own pages: **Home**, **Apps & tools**, and **Look**. Below a divider, under **Panels** in the full rail, shortcuts open Sound, Network, Bluetooth, the system monitor, weather, the calendar, or notifications in the menu's place. Studio and the power menu get buttons at the top, so the rail does not repeat them. **Reload config** lives on Apps & tools.

**Rail** (Studio → Bars → Drop-down panels, under Main menu) shows each entry's name, or icons only. **Rail height** either keeps the rail as tall as its buttons or stretches it to the panel's height, with buttons spread evenly from top to foot. The divider then stays halfway between the pages and the shortcuts, over a mashrabiya lattice rising from its foot and fading out on its way up.

On a split bar (glass pills, island, micro pill, notch, Segmented, Tile dock), the gaps between the pieces are the desktop, so right-clicking them opens the desktop menu. Turn on **Main menu in the bar's gaps** (Studio → Bars → Bar → Behaviour) and a right-click anywhere in the bar's strip opens the main menu instead. Studio keeps that switch locked until a right-click on empty bar space opens the main menu. First set **Right-click on empty bar space** to The bar's main menu and turn **Click through empty space** off, both in the same Behaviour section. See [Configuration → Main menu](configuration.md#main-menu). The desktop menu is still one right-click anywhere else on the desktop, or **Desktop menu** on the main menu's Apps & tools page, which opens it where you clicked.

Open **Look** in the main menu to pick a theme. The cards fill the available height. Longer catalogues use compact scrolling rows. Built-in names follow your language in the menu and in Studio, while custom theme names stay as you wrote them.

### How Studio explains itself

Every Studio page reads like a short table of contents. Related settings sit together in collapsible sections, each with a one-line preview of what is inside and a count of how many you have changed. A control that does not apply to your current layout says why, and every section has a one-click Reset.

## Looks

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="screenshots/looks-dark.webp"/>
    <source media="(prefers-color-scheme: light)" srcset="screenshots/looks-light.webp"/>
    <img src="screenshots/looks-light.webp" alt="The six Looks, each on a wallpaper of its own: Corniche Dusk (glass pills and a stacked-digits clock over a rose sunset), Pharos Ink (a hairline bar over ink contours), Montaza Crimson (a calligraphy clock over a red and amber glow), Qaitbay Forest (a giant stacked clock over green hills), Anfushi Wave (a glowing wave over layered sea) and Night Frame (a side bar framing the northern lights), in dark mode or light mode to match your page" width="100%"/>
  </picture>
  <br/>
  <sub>The six Looks, one click each in Studio → Themes.</sub>
</p>

Six looks ship in Studio → Themes, below the live preview and its wallpaper colors: Corniche Dusk, Pharos Ink, Montaza Crimson, Qaitbay Forest, Anfushi Wave, and Night Frame. Each one sets the bar style, widgets, palette, typography, and radii together. The palette comes from Mandara's HCT/OKLCH colour engine.

Your own setup is saved first. **Restore my look** brings it back in one click. Switching looks also switches off the plugins the previous look turned on, never ones you had on yourself. A look never changes your wallpaper, and **Use my wallpaper's colors** keeps the palette that wallpaper produced. `mandara msg look list|apply|restore` scripts all of this.

<table>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: light)" srcset="screenshots/look-corniche-dusk-light.webp"/><img src="screenshots/look-corniche-dusk.webp" alt="Corniche Dusk over a rose sunset: glass pills, a stacked-digits clock, a system monitor and a now-playing card with lyrics" width="100%"/></picture><br/><sub><b>Corniche Dusk</b></sub></td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: light)" srcset="screenshots/look-pharos-ink-light.webp"/><img src="screenshots/look-pharos-ink.webp" alt="Pharos Ink over ink contour lines: a hairline bar with mini stats, a greeting clock and a calendar card" width="100%"/></picture><br/><sub><b>Pharos Ink</b></sub></td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: light)" srcset="screenshots/look-montaza-crimson-light.webp"/><img src="screenshots/look-montaza-crimson.webp" alt="Montaza Crimson over a red and amber glow: an island bar, a framed clock and framed bars" width="100%"/></picture><br/><sub><b>Montaza Crimson</b></sub></td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: light)" srcset="screenshots/look-qaitbay-forest-light.webp"/><img src="screenshots/look-qaitbay-forest.webp" alt="Qaitbay Forest over green hills under the moon: an edge bar, a giant stacked clock and the dock media chip" width="100%"/></picture><br/><sub><b>Qaitbay Forest</b></sub></td>
</tr>
<tr>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: light)" srcset="screenshots/look-anfushi-wave-light.webp"/><img src="screenshots/look-anfushi-wave.webp" alt="Anfushi Wave over layered sea: the micro pill, a superscript clock, katakana down the side and a glowing wave visualizer" width="100%"/></picture><br/><sub><b>Anfushi Wave</b></sub></td>
<td width="50%" valign="top"><picture><source media="(prefers-color-scheme: light)" srcset="screenshots/look-night-frame-light.webp"/><img src="screenshots/look-night-frame.webp" alt="Night Frame under the northern lights: a side bar framing the screen, a greeting clock, a calendar card and mirrored bars" width="100%"/></picture><br/><sub><b>Night Frame</b></sub></td>
</tr>
</table>

### Cursor themes

Cursors are an opt-in plugin (`cursors`). While it is off, Mandara leaves your cursor configuration entirely alone, and Studio → Themes → Cursors shows that with one button to turn it on.

Turn it on and the tab shows your active cursor drawn from its own files at its size. Every cursor setting is there: size (24 / 32 / 48 / 64 px chips), hide while typing, hide when idle, the software cursor of Hyprland and Umbriel, and Hyprland's hide on touch. Below that sits a gallery of the ten themes below, with author, licence, and variants for each.

- Bibata Modern
- macOS
- Qogir
- Phinger
- Catppuccin
- BreezeX
- Vimix
- Banana
- Nordzy
- Rosé Pine

One click downloads the pinned GitHub release, verifies its SHA-256, and installs it to `~/.local/share/icons`. Apply changes the cursor live on MangoWM, Niri, Hyprland, Umbriel, Sway, and River, and in X11 apps through `~/.icons/default`. Remove only ever deletes what Mandara installed. Nothing is bundled in the binary.

Your own cursor themes install from an archive, a folder, or a link. A link carries no known checksum, so Mandara marks it unverified and Studio asks first. Themes already on your system are listed with previews. `mandara msg cursor list|install|apply|remove|import` scripts all of it.

<p align="center">
  <img src="screenshots/studio-cursors.webp" alt="Studio → Themes → Cursors: the applied cursor drawn at 32 px, the cursor settings and the theme gallery with previews, licences and variants" width="100%"/>
  <br/>
  <sub>Studio → Themes → Cursors: the applied cursor, its settings and the theme gallery.</sub>
</p>

### Icon themes

Icon themes are an opt-in plugin (`icon-themes`). While it is off, Mandara changes no icon setting.

Turn it on and Studio → Themes → Icons offers the fifty most popular open-source icon themes, Papirus, WhiteSur, Tela, Colloid, Flat Remix, Kora, Gruvbox Plus, and more, with search and style and light / dark filters. Previews are drawn from each installed theme's own icons. One click downloads the pinned archive, verifies its SHA-256, and installs it to `~/.local/share/icons` without running any script from it.

Apply sets the icons for Mandara's launcher, dock, and tray, and for your desktop through `gsettings`, GTK `settings.ini`, `kdeglobals`, and qt5ct / qt6ct. **Follow your desktop** puts back what was there. Your own icon sets install from an archive, a folder, or a link. `mandara msg icons list|install|apply|remove|import` scripts all of it.

## Desktop widgets

Five new designs join the existing widget families:

| Family          | Designs                                        |
| --------------- | ---------------------------------------------- |
| Calendar card   | Date ticket, Perpetual calendar |
| Desktop weather | Weather ribbon, Thermometer, Humidity rose     |

The thermometer uses today's reported range. When weather is missing it shows an unavailable state instead of a sample reading.

Add widgets in **Studio → Desktop → Widgets → Add a widget**. Clock families have a **Style** choice. Weather and date widgets have a **Layout** choice. Size, colour, font, plate, and placement use the same editor as the existing widgets. Eligible kinds can also go on the [login and lock screens](lock-and-login.md#widgets-on-login-and-lock-screens).

<table>
<tr>
<td width="50%" valign="top"><img src="screenshots/widgets-desk.webp" alt="A cookie analog clock, a quote, a month calendar, a taped to-do list on torn paper, a sticky note, the focus timer and upcoming events" width="100%"/><br/><sub><b>Productivity</b>: a to-do list you tick, a sticky note, the focus timer, calendars</sub></td>
<td width="50%" valign="top"><img src="screenshots/widgets-music.webp" alt="A player card, a pocket player, a cover cut to a flower, a side pill, an LED meter, a dot-matrix clock and the desk cat" width="100%"/><br/><sub><b>Now playing</b>, an LED meter and the desk cat</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="screenshots/widgets-you.webp" alt="Digit tiles, the year in dots, a profile card on a squircle with a hard shadow, wavy gauges, quick toggles and a volume slider" width="100%"/><br/><sub><b>You</b>: a profile card, toggles and sliders</sub></td>
</tr>
</table>

### What you can put on the desktop

Hero clocks come in stacked-digits, ring, minimal, and analog dial forms (a scalloped dial with dot hour marks, capsule hands and, in the pill date style, the date and weather under it), with an optional seconds hand. The ring clock is a tonal disc with a thick wavy progress line round the time inside it. The minimal clock is a simple stadium pill: the date over a huge time, with how much of the hour or day has passed under it as a small accent line. You can turn that percent line off in Studio. There is weather as an expressive two-tone card (the temperature and its icon in one pane, the place, the condition, humidity and wind in the other), a world clock as a tonal card listing your cities with their times (click its + to choose them in Studio), and a countdown you build from tiles: minutes left today in a scalloped badge, days to the weekend, to next month and to next year, or your own date. Show one tile, two side by side, or all four in a grid. It is the same widget either way. You pick which measures it shows in Studio.

More clock faces are sold in Studio's gallery under one tile per family, Analog and Digital, plus the classic clock, each with a **Style** choice. The faces are the time in a shape, dot-matrix digits on a tonal plate, a digit in each connected tile, a slanted HUD, and hands over giant numerals. The classic clock's face is two stacked rows of giant digits with no colon: the hours over the minutes, each digit tucked into the next and the rows overlapping, the digits in two tones in a checkerboard and nothing behind them but a soft shadow. Where the digits overlap, the front tone cuts the back tone along its own contour, so you see the wallpaper in the channel between them. Seconds or AM/PM sit small at the top corner. The Digital family's stacked-digits clock puts the same woven rows bare on the wallpaper, in the foreground and accent tones, with the small seconds or AM/PM at its top corner and no date. Both faces round their digits' corners by how much you ask in Studio (**Rounded numerals**, soft by default); a font without a roundness axis keeps its square corners.

Beyond clocks, you can place painted month, agenda, and date-tile calendars and a week strip on its own rounded card, its month in a pill and today on a small accent tile; weather as a sentence, a disc, or an hourly chart; a profile card; quick toggles whose tiles change shape when switched; volume and brightness sliders; what plays on a player card; a pocket player; a shaped cover, a side pill, or lyrics; your processor, memory, graphics, shared graphics memory and temperature as separate cards (each with its value big, its recent history under it and the other readings in its foot; pick several in Studio and they sit side by side as tiles); screen time; an "at a glance" line; your GitHub contribution year; exchange rates; Claude Code's token use; and a dark to-do and notes card, with a tab for each: tick and delete tasks where they sit, click a note to open it, and use its + to add in the panel.

Clicks work on the desktop itself. You can toggle, open, copy, and play right where the widget sits, and `mandara msg desktop widgets press <id> <action>` does the same from a script.

Clocks and calendars redraw once a minute. Only a seconds hand, or the stacked digits' small seconds, animates each second, and only while the desktop is in sight. GitHub contributions and exchange rates go online only once you switch that on. The AI usage widget reads its logs only once you allow it.

A widget that still needs setting up, with no GitHub user for example, fetching off, or its plugin off, shows its icon and a short line saying why. Where a setting fixes it, a **Set up in Studio** button opens exactly that setting. A widget with nothing to show yet does the same. Studio's gallery shows each widget with sample data, marked Preview.

### Shapes and frames

Every painted widget can sit on a circle, a squircle, a scalloped cookie, a flower, a pentagon, chamfered corners, a stadium pill, a slanted card, or torn paper. Add an outline, a soft or hard directional shadow, and a header line. Frames include a classic window title bar, washi tape, and a polaroid. Any widget can be turned and mirrored.

The same shapes are offered wherever a widget draws a check box, a cell, a cover, or a marker, so a widget can look like the original you have in mind. Studio → Desktop → Widgets → Shape and frame holds these choices.

<p align="center">
  <img src="screenshots/studio-widget-shape.webp" alt="Studio → Desktop → Widgets: a widget's look with plate, shape (rectangle, circle, squircle, cookie, flower, pentagon, chamfer, stadium, slanted, torn paper), outline, hard or soft shadow, chrome and header" width="100%"/>
  <br/>
  <sub>Studio → Desktop → Widgets: the plate, <b>Shape and frame</b>, outline, shadow, chrome and header of one widget.</sub>
</p>

### Each widget, your way

Size, opacity, colour, and accent are per widget. Accent can follow the wallpaper automatically, use the theme's colour, or be your own `#rrggbb` or `oklch(…)` value. Alignment, a shadow or glow with its strength, and a frosted glass or solid plate behind the widget all have their own controls. The plate has its own opacity, corners, and padding.

Fonts follow Typography → Desktop widgets, using the display face until you choose one. Any widget can also take another role or its own family from the searchable font list.

Numbers, dates, and language are per widget too. Digits are Western `123` in every language. The calendar can be Gregorian or none. A language for day and month names also sets the reading direction. Widgets made before these options existed keep what they showed.

With weather enabled, a desktop weather widget keeps its forecast active even without a weather item in the bar or sidebar. Weather cards follow the widget's chosen language and reading direction.

### Widgets are plugins

Each widget kind comes from a first-party plugin under Studio → Plugins → Desktop widgets: Desktop clocks, Now playing card, Calendar card, Desktop weather, Desktop world clock, Countdown, Desktop shortcuts and you, and Desktop info. Switching a plugin off hides its widgets without removing them, and takes it out of the Add widget menus. Third-party WebAssembly plugins can offer desktop widgets too ([PLUGINS.md](../PLUGINS.md#desktop-widgets)).

Two widget kinds sit on their own tiny surfaces, which exist only while shown: a now-playing card with art, wavy progress, and synced lyrics, and a calendar card.

Every widget stays fully on screen and clear of the bar at any resolution. Widgets are drawn in software into small shared-memory layers, so they use no video memory. They redraw only when they change, nothing runs until you add one, and a removed widget's layer is freed at once. Moving a widget only moves its layer. It is painted again once, where you drop it.

### Gallery previews

The widget gallery fits each preview to its card and renders at your display's pixel density, with larger calendar miniatures. Media previews use a clearly labelled sample track and cover. They do not need a running player and do not read your listening history. Quick toggles and sliders show sample states. Your desktop itself still shows only real media and control states. A player widget with no player loaded keeps its face and size around a "Nothing playing" placeholder instead of disappearing, and a stats widget whose readings this machine has none of shows an empty state too.

<table>
<tr>
<td width="34%" valign="top"><img src="screenshots/desktop-menu.webp" alt="The desktop's right-click menu with the Add widget flyout listing widgets from the desktop widget plugins" width="100%"/><br/><sub><b>Right-click the desktop</b></sub></td>
<td width="66%" valign="top"><img src="screenshots/desktop-edit.webp" alt="Desktop edit mode: widget outlines with name chips and a remove button, a resize handle and the floating toolbar" width="100%"/><br/><sub><b>Edit the desktop in place</b></sub></td>
</tr>
</table>

### Right-click the desktop

Right-clicking the desktop opens a ring menu: icon buttons on a ring of chromatic glass that blooms out of the click. The ring holds Edit desktop and Add widget, show or hide widgets, change or skip the wallpaper, Themes & looks, display settings, a terminal, a screenshot, and Studio. Add widget offers a few widgets from every desktop widget plugin that is on: clocks, the player card, CPU, RAM, GPU and temperature cards, an "at a glance" line, a profile card, quick toggles, weather, a world clock, a countdown, the now-playing and calendar cards, and any third-party plugin's widgets. Studio has the rest.

A few controls shape how the rings behave:

- **Point, or flick.** A glowing arc follows the pointer round the ring, and the middle names the item, with its keybind. Click to pick it. Or hold the right button, move toward an item, and let go. One motion, no aiming. A plain right-click leaves the ring open. Arrow keys, Tab, and Home / End turn the selection. Enter picks, Esc closes. Click the middle or anywhere outside to close, and right-click elsewhere to move the ring.
- **Add widget** opens an outer ring of glass pearls next to its item: its shelves (Clocks & time, Music, System, Weather, More widgets; a shelf of one widget is that widget). Pointing at a shelf opens its widgets as the next ring out, every widget with an icon of its own. With ten widgets or fewer, they sit on one ring. Flick through the levels in one motion and let go on a widget. The middle, or Esc, goes back one level. Near a screen edge or corner the rings move in, or turn, so every item stays on screen on every display and scale, mirrored in right-to-left languages. The classic list keeps one flyout, with a hairline between shelves. The poster card instead groups its rows in tonal blocks, fills the row under the pointer as one bright pill, and opens Add widget as pages inside the card (shelves, then their kinds; ‹ goes back).
- **Motion** follows Studio → Motion (speed, feel, reduced motion, where a short fade replaces the bloom) unless you give the ring its own speed.
- **Studio → Desktop → Context menu** picks the ring, the classic list or the poster card, which items show and in which order, and programs of your own (a name, an icon, and a command, run directly, never through a shell). It also sets the ring's size, its items' size, where labels go (in the middle, beside the ring, always), how it opens (click, press-drag-release, or both), when Add widget opens, the glass opacity, and the animation, with a live preview. Ring-only settings lock while another style is picked, with the reason said.

### Edit the desktop in place

Edit desktop gives every widget an outline and its name. Drag to move it, pull the corner to resize, and it snaps to the screen's edges and centre lines. The × on a widget's name removes it in one click. Right-click it to duplicate or hide it.

With more than one monitor, the same menu keeps a widget on this display only, or shows it on every display again. A widget you add goes on the monitor you added it on, so each screen can have its own set. Studio → Desktop → Widgets → Displays picks them too. Edit mode's own popups (right-click a widget, or right-click empty space to add one) follow the context menu's style: with Poster picked they are poster cards too, and adding a widget drills shelves → kinds instead of one long list.

A floating toolbar holds Add widget, Undo, Open in Studio, and Done. New widgets start in front of the wallpaper's subject and on a free spot, so they show the moment you add them. Nothing of edit mode stays in memory once you are done. The same widgets live in Studio → Desktop → Widgets with a live preview. Tiles already on the desktop are ticked there, and Remove duplicates clears exact copies.

A now-playing chip can also ride at the end of the dock.

## Every value is a setting

Everything you can see or feel is a setting in Mandara Studio: sizes, radii, colours, fonts, springs, delays, refresh intervals, list lengths, and alert thresholds. Each one has a default, a bounded range, and a reset, and applies live. Plugin options such as refresh rates, rows shown, and warning levels live in each plugin's settings window. [docs/configuration.md](configuration.md) lists every setting by Studio page.

A test keeps new hard-coded sizes and timings out of the shell. Anything that must stay fixed is a named, documented constant instead.

## Sound

Mute all is one switch, available in the sound panel, in quick settings, by middle-clicking the bar's sound icon, and as `audio mute-all toggle`. It mutes every output, hardware and virtual sinks such as EasyEffects', and every app. New sounds stay muted while it is on. The switch survives a shell restart, and turning it off restores exactly what you had muted yourself.

Per-app volume gives every app playing sound a row with its icon, what it is playing, a volume slider up to 150 %, a mute button, and a button that moves it to another output. Several streams from one app fold into one row. The row of the player the media panel controls sets that player's own volume (0 to 100 %, like its own slider) when the player allows it, because such a player puts its level back on its sound whenever you play or pause. Studio's mixer does the same. From a terminal, `media volume set 40` sets it, and `media status` reports it as `volume`, from 0 to 1, or `null`.

Shell sounds come from your freedesktop sound theme, decoded in pure Rust, and stay quiet while media plays.

## Keyboard shortcut cards

<p align="center">
  <img src="screenshots/studio-shortcuts.webp" alt="Keyboard shortcut cards: Alt+V and Super+Shift+V open the clipboard, Print, Alt+Print and Ctrl+Print take screenshots, with conflict badges" width="100%"/>
  <br/>
  <sub>Studio → Keyboard shortcuts: Alt+V for the clipboard, Print for screenshots, and the <b>Used by your config</b>, <b>Duplicate</b> and <b>Needs Super, Ctrl or Alt</b> badges.</sub>
</p>

Studio → Keyboard shortcuts shows every binding as a card. Click the keycap chip and press the keys to record a new chord. Each card checks itself as you type. It shows **Duplicate** when two Mandara binds share a chord, **Needs Super, Ctrl or Alt** when a bind would swallow plain typing, and **Used by your config** with the exact file and line when your own compositor config already has that chord.

Mandara never overrides a key you already use. Its binds go into its own drop-in file for MangoWM, Niri, Hyprland, Umbriel, or Sway, and on River they go out as `map` commands. Keys your `init` maps stay yours.

## Display reconnection

The shell follows displays as they connect, disconnect, or change logical size. A monitor returning through a display switch gets its bar and dock back automatically. Choices in Studio → Displays, including Main display and individual connector names, remain saved while a display is away.
