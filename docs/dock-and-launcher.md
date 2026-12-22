# Dock and launcher

The dock is an opt-in, macOS-style strip for pinned, running, and recent apps. The launcher is the fuzzy search you open with Super+Space. They share the same screen edge, so this page covers them together.

<p align="center">
  <img src="screenshots/dock.png" alt="The dock: pinned apps, the Applications folder, the Downloads stack and the Trash" width="70%"/>
  <br/>
  <sub><b>Dock</b>: pinned and running apps, the Applications folder, Downloads and the Trash.</sub>
</p>

<table>
<tr>
<td width="33%" valign="top"><img src="screenshots/launcher.webp" alt="The launcher above the dock: a list of apps (Browser, Calculator, Calendar, Camera, Chat, Clocks, Contacts) with their descriptions, and the search field for apps, settings, commands, calculations and emoji" width="100%"/><br/><sub><b>Launcher</b>, attached above the dock</sub></td>
<td width="33%" valign="top"><img src="screenshots/dock-applications.webp" alt="The dock's Applications folder: a searchable grid of apps with category chips" width="100%"/><br/><sub><b>Applications folder</b></sub></td>
<td width="33%" valign="top"><img src="screenshots/dock-downloads-fan.webp" alt="The Downloads stack fanned out: the newest files on an arc, Open Downloads · 6 more at the top" width="100%"/><br/><sub><b>Downloads fan</b></sub></td>
</tr>
</table>

## The dock

The dock sits at the bottom, left, or right of each display. Icons stand on their own with no per-icon plate. Running apps get dots, and icons can carry notification and progress badges. Launching and attention-seeking apps move, so you can see what just happened.

Pick a **Spring feel** in Studio → Dock: Crisp, Fluid, Taut, or Off. **Auto-squircle** bakes irregular theme icons into a disk-cached 128×128 tile so they match the rest. A click can focus or cycle windows, or minimize and restore them. You choose in the same place.

### Animations

Launching apps bounce, pulse, or send out ripples until their first window appears. Apps asking for your attention bounce, pulse, or wiggle. Open-app dots grow in and shrink away. An icon dips when one of its windows minimizes. Icons grow in, shrink out, and slide over when you add, remove, or reorder them. The dock itself slides, fades, or zooms in and out.

Pick each style in **Studio → Motion → Dock**, or turn it off there. See [Motion](motion.md#dock). A **Hover** style makes the icon under your pointer rise a little, or gain a soft plate behind it.

### Material and grain

The dock material is Classic glass or Liquid glass. Classic glass uses the frame colour, a 1 px specular rim, and a soft shadow. Liquid glass is a translucent tinted body that deepens toward the bottom, with a bright top edge, light gathered inside its edges, and a soft lens across its upper half. **Gloss** and **Refraction** tune it to taste.

Mandara draws both materials itself, so they look the same with or without your compositor's blur. Shadows stay tight either way. Either material can wear grain: Fine, Film, Paper fibre, or Speckle, neutral or in the theme's surface colour, with its own strength, speck size, and contrast. One small tile is drawn once in the background and painted pixel for pixel, so grain stays crisp at fractional scales. Every edge, icon, and mark lands on the device pixel grid, and the hover plate's corners stay concentric with the glass around it.

### Indicators and labels

Running apps can show one dot, a dot per window, a bar, a soft line of light (Glow), or nothing. Separators are a hairline or only a gap. App names show as a pill or in the dock's own material, at once or after a delay you set. Once labels appear, they follow your pointer from icon to icon at once instead of waiting again.

### Right-click an icon

Right-click any icon for its windows, New Window, and the app's own actions, plus Options ▸ Keep in Dock ✓ · Open at Login ✓ · Show in Files, Show All Windows, Hide, and Quit or Force Quit. Hide explains itself and locks when your compositor cannot minimise windows, including on Niri. Unpinning a running app keeps its icon until it quits.

### Adding and moving apps

**Add app…** (Studio → Dock, or right-click the dock) searches your installed apps. Drag icons to reorder them. Drag a running app in to keep it. Drag one away from the dock to remove it, poof and all. Running apps that are not pinned can be dragged among themselves too. The dock keeps that order until they quit.

The launcher button behaves like a pinned app. It starts first by default. Drag it anywhere among your pinned apps, or run `mandara msg dock move launcher 2`. Remove it from its right-click menu, or by dragging it away. Bring it back with **Keep the launcher in the Dock** in the dock's own right-click menu, or **Add the launcher** in Studio → Dock. It opens the launcher and wears the bar's launcher icon. Docks from before 0.23 keep their button where it was: first, or after the pinned apps when it sat at the end.

### Applications folder

A dock folder beside Downloads opens a Launchpad-style grid of every app. You can search it and filter by category chip, sort A–Z, by Most used, or by Categories, and right-click for Keep in Dock, Open at Login, and Uninstall…. Drop an app package on it and Mandara installs it, with a progress ring on the new icon.

### Stacks and the Trash

Downloads and any folder you add open as a fan of the newest files on an arc. The fan pops out of its icon as one piece, with Open Downloads · N more on top for the rest. Or open it as a glass grid, with keyboard navigation, type-to-filter, and a right-click menu.

A file opens in the app you picked for its type in Studio → Applications → Defaults, or in your system's default app when you have not picked one. A folder opens in your file manager. The Trash takes dropped files and opens in your file manager too.

The dock stays put while a stack, a menu, or the Applications grid is open. Auto-hide resumes cleanly when you close it.

### Auto-hide and scripting

Auto-hide can be off, on, or only when a window overlaps. It reveals at the screen edge. Every dock setting is live in Studio → Dock.

Scripts have their own commands: `mandara msg dock pin|unpin|toggle-pin|move <app>`, `dock add`, `dock stack add|open <folder>`, `dock applications open`, and `dock trash`.

## The launcher

Super+Space opens the launcher. It searches apps, settings, every plugin and command, and a calculator. Slash commands (`/g`, `/yt`, `/wiki`, `/gh`, `/todo`, `/note`, and your own) and skills, which are named routines, live there too.

Providers take their own prefixes: `:` for emoji, with English or Arabic names; `@` for open windows; `#` for clipboard history; `*` for wallpapers; and `~` for files.

**Type in the overview** (Studio → Launcher, off by default) works on Niri and Umbriel. Typing while the compositor's own overview is open opens the launcher with what you typed. The arrow keys still move through the overview. Esc and Enter close it. Leaving the overview closes that launcher.

An empty search field lists what a query can start with. You get `/` and `=`, then `!` for the AI Shell Agent while it is switched on ([Local shell commands](command-agent.md)), then each provider that is on, with the prefix you gave it. The list is the same in every look, and it follows Studio while the launcher stays open.

Loading happens in the background. Recent-file metadata, usage history, wallpaper folders, apps, and icons load without blocking your typing or other shell commands, even on a slow drive. The same item stays selected when results refresh. Catalog snapshots are released after the last launcher closes. From a script, `launcher search` and `launcher run` wait only for the data they need, and stop waiting after ten seconds if a drive does not respond.

### Tab completion

Tab finishes a command line as you type it. `display bri` becomes `display brightness `, then each argument finishes in turn: the connected outputs (also after `record screen`, where the display is the argument), a percentage, an enum's choices, on / off, a theme id, a plugin id, a language, or the values the command's own examples show for that exact command line. A command line starting with `/` completes even its first word. Where there is nothing to finish, Tab still moves the selection down.

The launcher also learns what you open. Frecency ranking is kept on this computer, with up to 1,024 recent ranking entries. Pinned and recent apps show first, and desktop actions such as New Private Window appear in the results.

### Placement and icons

Float the launcher in the middle of the screen, or attach it to the top or bottom edge at the left, middle, or right. On the bar's edge it grows out of the bar like a panel: a flare on the edge frame, a floating card under pills or the island. It can also grow out of the launcher button itself. Pick the spot on a screen diagram in Studio → Launcher, or run `mandara msg launcher placement top-left`.

The launcher button in the bar shows Mandara's logo in colour. Studio → Launcher → Button icon swaps it for a bundled icon, your distribution's logo, any icon from your theme, or your own image (`[appearance] launcher_icon`).

Every app icon in the launcher, the dock, and its Applications drawer sits on one shape, a squircle by default. Theme icons drawn as squares, circles, or free shapes then read as one set. Pick Circle, or Theme's own to keep each icon as drawn (Studio → Launcher → App icon shape, `[appearance] app_icon_shape`).

### Launcher looks

Studio → Launcher → Launcher looks switches between four looks, one click each. `mandara msg launcher look classic|grid|beacon|poster` does the same from a script, and `launcher looks` lists them.

Classic is the list drawer described above, and it is the default. Grid shows every app as a large icon with its name, in as many columns as fit, with All, Pinned, and category chips on top. Arrow keys move in two dimensions in Grid, Tab switches the category, and the tiles reflow with a spring as you type. Beacon is a centred glass search bar in the upper part of the screen, in the style of macOS Spotlight. Round mode buttons sit beside it (Apps, Files, Actions, Clipboard, or Ctrl+1–4), and results appear under it once you type, under a Top hit and headings by kind.

Poster is a poster card. Your word is the giant search field at the top, with the result count at its right end. Under it, a bright strip shows the result Enter opens right now, verb and all. The rest are separated pills, or large icons with no card behind them when you pick the Grid layout. Placement, sizes, grouping, hints, the keyboard and every provider work exactly as in Classic. Settings that do not apply to the current style are shown locked in Studio, with the reason.

Any look's settings can change afterwards: grid icon size, grouping, keyboard hints, and the bar's width and height on the screen. The launcher keeps only the icons it shows decoded, 8 MiB at most, and frees them all when it closes.

## They share the edge

With the dock on, the bottom edge belongs to the dock. The launcher stops opening on hover, opens by click or keybind only, and floats above the dock instead of covering it.

## Alt-Tab window switcher

The window switcher shows live window previews (`ext-image-copy-capture`), keeps most-recently-used order, and switches on release. Started from a click or a script, it stays open until you choose.
