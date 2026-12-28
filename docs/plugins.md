# Plugins

Everything in Mandara is a plugin. Bar items, panels, and sidebar cards all come from plugins.

You will meet two kinds. Mandara plugins are first-party: bundled with Mandara and updated when Mandara updates. Third-party plugins come from the marketplace, from a folder of your own, or from your distribution, and they run sandboxed.

Studio → Plugins is the storefront for both kinds. **Discover** opens on a featured hero with the plugin's Dux icon tile and a small native preview, then curated shelves (Essentials, For your desk, Productivity, Media & capture, System tools, New & updated, Community picks), with one search box and filter chips. Cards draw compact M3 Expressive previews from the palette and icons instead of banner images; every card carries a one-click **Get / On** button. Open a card for its product page: its icon, preview, what it may access, its settings, and where it fits in the bar and sidebar. **Installed**, **Updates**, **Community** (the GitHub marketplace), and **Develop** (the authoring handbook) sit beside Discover.

A few plugins keep data in memory while they are on, and the rules differ by plugin. Home Assistant and Phone Connect keep their data cached while enabled. Feeds keeps only unread counts in the bar, and loads its history while its panel is open. Reddit keeps posts and comments while its panel is open and for a minute and a half after it closes, and its pictures go as soon as it closes.

Switching a plugin off clears its snapshots, and a late refresh cannot bring them back. Article read history is the exception: it stays on disk. An explicit home or device action that is already running can finish, but disabling the plugin prevents any follow-up refresh.

<table>
<tr>
<td width="50%" valign="top"><img src="screenshots/studio-marketplace.webp" alt="Plugins → Discover filtered to Desktop widgets: Calendar, Countdown, Desktop clocks and Desktop info, each with a Dux icon tile and a native preview" width="100%"/><br/><sub><b>Discover</b>: the desktop widget plugins with Dux icons and native previews</sub></td>
<td width="50%" valign="top"><img src="screenshots/studio-plugin-detail.webp" alt="The Desktop clocks product page: its Dux icon tile, native preview, info strip, more like this and what it does" width="100%"/><br/><sub><b>Product page</b>: icon, preview, more like this, permissions and settings</sub></td>
</tr>
</table>

The 95 first-party plugins (51 of them ship switched off, marked _opt-in_):

| Plugin                        | What it does                                                                                                                                                                                                                                                                                                                                                                       |
| ----------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Session**                   | Power and session menu                                                                                                                                                                                                                                                                                                                                                             |
| **Launcher**                  | Application launcher (Super+Space)                                                                                                                                                                                                                                                                                                                                                 |
| **Workspaces**                | Tags / workspaces with their apps                                                                                                                                                                                                                                                                                                                                                  |
| **Taskbar**                   | Pinned and running apps in the bar, sharing pins with the dock; click to launch, focus or minimize, or middle-click for a new window. Its settings pick a tray of the dock's classic or liquid glass (with grain), the running mark, how the focused app stands out, app names, one button per app or per window, window counts and coral for apps asking for attention _(opt-in)_ |
| **Active window**             | Focused window title                                                                                                                                                                                                                                                                                                                                                               |
| **Clock**                     | Time, date and calendar as a poster: the selected day as one giant word, the ticking time and what's next on a primary strip, a month calendar and the day's agenda as pill rows                                                                                                                                                                                                 |
| **Keyboard layout**           | The active keyboard layout; click to switch                                                                                                                                                                                                                                                                                                                                        |
| **Language**                  | Switch the interface language instantly                                                                                                                                                                                                                                                                                                                                            |
| **Media**                     | MPRIS now playing and controls                                                                                                                                                                                                                                                                                                                                                     |
| **Resources**                 | CPU, memory and disk usage                                                                                                                                                                                                                                                                                                                                                         |
| **Mini stats**                | CPU, memory, network, temperature and battery as compact numbers in the bar _(opt-in)_                                                                                                                                                                                                                                                                                             |
| **Process hunter**            | Find running processes by name or PID and end them                                                                                                                                                                                                                                                                                                                                 | _(opt-in)_ |
| **Fetch**                     | Your system as a poster window: your name, the live figures and your theme as type, made to be captured and shared (its bar icon or `fetch open` opens it; `fetch text` prints the same summary as text) _(opt-in)_                                                                                                                                                                                                                                                                                                                                                                    |
| **Backups**                   | Encrypted backup snapshots, native Btrfs snapshots and reviewed storage cleanup ([guide](backups.md)) _(opt-in)_                                                                                                                                                                                                                                                                   |
| **App permissions**           | Inspect Flatpak access and edit personal sandbox grants with backups and Undo ([guide](app-permissions.md)) _(opt-in)_                                                                                                                                                                                                                                                             |
| **Drives**                    | Mounted filesystems and removable drives: mount, unlock and safely remove                                                                                                                                                                                                                                                                                                          | _(opt-in)_ |
| **Containers**                | Docker and Podman containers: status, live usage, logs and controls                                                                                                                                                                                                                                                                                                                | _(opt-in)_ |
| **Services**                  | systemd units: failed alerts, start, stop, enable and journal                                                                                                                                                                                                                                                                                                                      | _(opt-in)_ |
| **Power**                     | Power profiles, battery health and charge history                                                                                                                                                                                                                                                                                                                                  |
| **Updates**                   | Pending package updates from pacman, the AUR, APT, DNF, Zypper and Flatpak                                                                                                                                                                                                                                                                                                         | _(opt-in)_ |
| **Network**                   | Wi-Fi and wired connectivity as a poster: the connection as a giant word, live throughput on a primary strip, a switch per saved VPN                                                                                                                                                                                                                                                                                                                          |
| **Bluetooth**                 | Bluetooth devices as a poster: the first connected device as a giant word with its battery, a primary strip spotlighting it, and separated pill rows to connect, with the battery ring on every connected device                                                                                                                                                                                                                                                                                                                                                                  |
| **Audio**                     | Output/input selection, volume and microphone as a poster: one output hero with the device, its level and its slider (the live spectrum inside it only while something plays), a compact microphone card, device rows to switch, and per-app cards only while apps are playing                                                                                                                                                                                                                      |
| **Equalizer**                 | A ten-band equalizer for everything you hear, run by PipeWire: a live response poster, vertical Material 3 Expressive sliders, grouped scrollable presets, per-output curves and automatic clipping protection _(opt-in)_                                                                                                                                                                                                                           |
| **Performance** | Studio → Performance: the shell's live CPU, memory and video memory, Studio's own usage, and frame-time and memory diagnostics while the page is open. Switched off or removed (even with the page open), the page stops sampling and polling at once, drops the history it kept (all but the newest reading, which Home's Shell status keeps showing, and any still on their way, even if you switch it straight back on) and offers the plugin; Restart shell and Quit Mandara stay below the offer, `diagnostics …` keeps answering for bug reports, and Home's Shell status keeps its own sample (switched off while Home shows, Home keeps its CPU trend, but Performance switched back on graphs nothing older than the newest reading, nor one still on its way). It saves nothing, so switching it off loses nothing |
| **Profiles & backups** | Studio → Profiles & Backups: recent changes with Undo, saved profiles, export and import, page resets and the support report, plus `profile list\|save\|apply\|delete`. Switched off or removed, `profile …` is refused, Studio keeps no history of changes and lets go of the copies it held, and the page offers the plugin. Saved profiles stay on disk, “Reset a page” stays below the offer, and `config export\|import\|reset` always work |
| **Maintenance** | Studio → Maintenance: health checks with safe repairs, optional downloads (OCR and depth models, the Qur'an text), cache size and clearing, and backups to restore. Switched off or removed, no new check or storage scan starts (one already running finishes its remaining checks and its cache scan in the background, and Studio throws the results away), Studio drops the last results at once (even if you never reopen the page, and even if the plugin is switched off and straight back on from the terminal) and the page offers the plugin; “Back up now” and “Factory reset” stay below the offer, with the result of the last job (where a backup went, or why it failed), and downloaded models, data and backups stay on disk for the plugins that use them. A repair, download, removal or cache clean-up still running finishes its current step, then stops (a Hadith library download is handed to the Hadith plugin as it starts, and goes on in its panel): a file being written is written whole first (a download's half-done part is thrown away), and nothing after that step runs and no check runs, though a step that finished still tells the plugin using its files (a removed Qur'an download leaves the Qur'an panel too). A backup, restore or factory reset always finishes |
| **Privacy center** | Studio → Privacy: Offline mode, what the privacy indicators watch and the apps they never report, and the privacy monitor itself (it watches only while the Privacy plugin above is on too). Switched off or removed, the microphone and camera aren't watched, nor the screen unless Presentation mode is set to follow screen sharing (it keeps watching the screen for itself, so sharing still shows its notice) or Notifications → *Watch for screen sharing* is switched on (off until you turn it on; it keeps watching the screen too, quietly, so do not disturb still starts while an app shares it; *While sharing the screen* alone starts no watch), and the page says which of them still watches and offers the plugin. Screen sharing counts only on the desktop portal's own word (and a session's own creator closing it), so other apps can't fake or end a share, and only shares that start while the watching runs are seen. Studio warns when the running shell is older than Privacy center (its switch wouldn't stop the watching there) and offers to restart it; Offline mode keeps its saved value, so switching it off never lets Mandara go back online |
| **Date, time & location** | Studio → Date, Time & Location's clock side: the system time zone and network time (with a fix when they disagree with your location), the clock and date formats, and `time`, `time zone`, `time zones`, `time auto`. The clock is essential, so switching it off or removing it changes nothing you see: the formats and time zone keep applying and the clock still redraws when the system time changes. The system clock card is released the moment it goes off, the format rows wait behind the plugin's offer and the time commands are refused; the 24-hour clock, week start, location, weather and calendar events stay on the page, and the bar clock's *Show seconds* (also on the Bar page) and *Date in the bar* stay with the Clock plugin. The format rows waiting are *Leading zero*, the bar and lock screen time and date formats, *Date language*, *Week numbers*, *Weekend*, *Hijri dates* and *Eastern Arabic numerals*. The Clock plugin's settings list the bar clock's and its calendar's among them (all but the lock screen formats) while Date, time & location is on. Switched off or removed, its own settings offer it back instead of an empty list. Its details list its access: the system time zone and network time through systemd-timedated (each change asks for your password) and, while Weather is on, a time zone lookup for your location at open-meteo.com |
| **Typography** | Studio → Typography: interface, display, Arabic and monospace fonts, size and weight, and System font sync. Fonts are essential, so switching it off or removing it changes nothing you see: the shell keeps drawing with the fonts already chosen and the page shows them under the plugin's offer. Automatic font sync pushes nothing more, and a sync already waiting or under way stops before its next group of targets (Fontconfig with browsers and Flatpak apps, then GTK, Qt and KDE): a group it has started finishes, every Flatpak app's drop-in included, and what it already wrote stays; a restore of fonts it set, for sync switched off or a target deselected, runs to its end once it has started and otherwise waits for the next one; `mandara msg fonts sync` still syncs on demand). The settings wait behind the offer, but the page still offers to authorize a Fontconfig folder owned by root, which `fonts sync` sends you there for. If that folder holds a drop-in at Mandara's file name that Mandara didn't write, the page keeps it and asks you to move or rename it instead of offering to authorize |
| **Motion** | Studio → Motion: animation presets with a live preview, choreography and per-surface speeds, plus `motion presets` / `motion preset`. Motion is essential, so switching it off or removing it changes nothing you see: every spring and speed already chosen keeps applying. The presets, their preview and the tuning rows wait behind the plugin's offer and the preset commands are refused; Follow system preference, Motion intensity, Reduce motion, the dock's animations and the window animation style and speed always stay reachable |
| **Radio** | Internet radio: curated stations by genre, your own stations and favourites, with live now-playing *(opt-in)* |
| **Window switcher** | Alt+Tab between your windows with live previews, optionally grouped by workspace (`switcher open --grouped` opens that view on its own), and Studio → Window Switcher. Switched off or removed, an open switcher closes, its kept previews are dropped and `switcher …` is refused, so Alt+Tab opens nothing; your Alt+Tab binding and switcher settings stay as they are, and `window …` commands keep working. Screen time shares the page and is unaffected |
| **Keyboard shortcuts** | Studio → Keyboard Shortcuts: Mandara's own shortcuts (press the keys to set one; chords your compositor already uses are flagged) and the Compositor tab that edits your compositor's native shortcuts with a backup and undo. Not the cheatsheet above. Shortcuts must keep working, so switching it off or removing it never touches a binding: Mandara's stay in its compositor drop-in and your compositor's stay in its config (River's live mappings stay applied; its `init` is never changed). Only the editing stops: the page offers the plugin and the shortcut scan, conflict lists and any unsaved edit are released at once (the undo of a saved edit is kept). A **Save** or **Undo** in the Compositor tab still waiting to write when it goes off, from Studio or the terminal (even off and straight back on), stops and writes nothing of its own; one already writing is published completely or rolled back and keeps its undo. If a file can't be put back, the transaction record is kept and the next save or undo puts it back first, even one the switch-off stops, and the error (with the backup) still reaches you as a notification. A save that applied but couldn't remove that record reports the error and offers no undo |
| **Quick settings**            | Poster toggle card for the sidebar: the Wi-Fi network in its header, filled tiles with a check when on, and brightness as one bright strip; plus an optional brightness chip for the bar                                                                                                                                                                |
| **Brightness**                | Screen brightness as a poster: the first display on a light hero that brightens with its level, its name and level stated once with its slider inside, and a compact slider card per remaining display (this panel's backlight and every external monitor over DDC/CI); scroll the bar icon to dim everything, and the brightness keys, the OSD and this panel always agree                                                                         |
| **Screenshot**                | Region, window and screen capture, and screen recording (GPU Screen Recorder, wf-recorder or the built-in AV1 encoder) with pause, sound and recent recordings                                                                                                                                                                                                                     |
| **Clipboard**                 | Clipboard history as a poster: the copy in focus as a content hero of its own kind (image, link, code, colour), entries sorted by kind with collections                                                                                                                                                                                                                                                                                     |
| **Notifications**             | Notification center as a poster curtain: triage filter pills with their counts, separated pill rows grouped by app with screenshot image previews; popups drawn as posters, with a coral strip when a notification is critical, and the joined drawer headed by its on-screen count                                                                                                                                                                                                                                                                                                                                                  |
| **Privacy**                   | Shows when apps use your microphone, camera or screen                                                                                                                                                                                                                                                                                                                              | _(opt-in)_ |
| **To-do**                     | Tasks grouped into lists, for the sidebar, bar and a desktop card that also carries your notes                                                                                                                                                                                                                                                                        | _(opt-in)_ |
| **Notes**                     | Markdown notes in topics, saved as .md files                                                                                                                                                                                                                                                                                                                                       | _(opt-in)_ |
| **Pomodoro**                  | Focus timer with breaks and session tracking                                                                                                                                                                                                                                                                                                                                       | _(opt-in)_ |
| **Weather**                   | Animated sky poster: current conditions over a living sky, the wettest hour on a strip, hourly and 5-day pill rows                                                                                                                                                                                                                                                                                                                             |
| **Wallpaper**                 | Wallpaper picker and desktop background                                                                                                                                                                                                                                                                                                                                            |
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
| **Bubble chat**               | What you type, floating in M3E chat bubbles: the focus hotkey (Super+Shift+B) keeps the keyboard in the bubble without moving it from your window, Escape gives it back, and the font (Google Sans Flex's weight, width, optical size, grade, roundness, slant, size and features), corners, opacity, width, position and display duration are settings _(opt-in)_                                                            |
| **Keystroke visualizer**     | Every key you press as M3E key caps, read from your keyboards (needs read access to `/dev/input`, the `input` group) without grabbing them: cap size, corner, opacity, position, duration, repeats, held modifiers and unified words are settings, and Super+Alt+K shows it _(opt-in)_ |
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
| **CI status**                 | GitHub Actions runs of your repositories as poster pages: the overall state and the run that matters first, then a page per repository and a page per run with its jobs and steps, and a notification when a run finishes. When CI status isn't in a bar, a live run's page can pin it to the bar as a Material 3 Expressive chip with job progress; the chip opens the run, clears when the run ends and the notification fires, and stays off when CI status is already in a bar _(opt-in)_ |
| **OpenCode Go**               | How much of your OpenCode Go plan is spent: the 5-hour, weekly and monthly meters with reset countdowns and the headroom left per day. Sessions and Quota are separate tabs: Sessions shows live local sessions — what each is doing now, its context-window usage and estimated cost — and their detail pages, while Quota keeps the plan poster and opens a scrollable usage report for 24 hours, 7, 30 or 90 days when you click a limit, cached per range in memory and on disk so reopening is instant. With OpenCode running locally it also finds private `opencode serve` sessions started by another app _(opt-in)_                                                                                                                                                                                                                                   |
| **Crash reports**             | Apps that crashed this week (systemd-coredump), with the report and a debugger a click away _(opt-in)_                                                                                                                                                                                                                                                                             |
| **Desktop clocks**            | Hero clocks on the desktop: an analog dial and the stacked-digits and classic clocks                                                                                                                                                                                                |
| **Now playing**               | The player card on the desktop while music plays                                                                                                                                                                                                                                                                                                                                 |
| **Desktop calendar**          | This month and this week on the desktop, with your events                                                                                                                                                                                                                                                                                                                          |
| **Desktop weather**           | The weather card with the temperature, sky, place, humidity, wind and days ahead                                                                                                                                                                                                                                                                                                    |
| **Desktop world clock**       | The time in other cities on the desktop                                                                                                                                                                                                                                                                                                                                            |
| **Countdown**                 | Days until (or since) a date, on the desktop                                                                                                                                                                                                                                                                                                                                       |
| **Desktop info**              | Separate CPU, RAM, GPU, shared-memory, temperature and battery cards (and a stats row of them), screen time and your GitHub contribution year                                                                                                                                                                      |
| **Desktop productivity**      | Clipboard, Focus Session, Color Code, Paste and Pomodoro cards for the desktop, with live clipboard history, picked colors and the shared focus timer                                                                                                                                                                 |
| **On-screen displays** | The brief pill for volume, brightness, the keyboard layout, lock keys and more, plus Studio → On-screen displays and `osd`. Switched off or removed, no pill shows, and the shell stops listening for changes and ends its lock-key watcher. `osd …` still answers (`"shown": false`; `osd kinds` lists every kind as off), so a script, hook or skill with a pill step carries on; external plugins get the same answer. Battery alerts set to show only as a pill arrive as notifications instead. Volume and brightness keys and the `brightness` and `volume` commands work as before |
| **Displays** | Studio → Displays: arrange your screens, with a keep-or-revert countdown, saved profiles that apply when the same monitors connect, and external monitor brightness, plus `display`. Switched off or removed, nothing moves: your screens keep their arrangement and the compositor drop-in stays as written. The shell stops watching for connected monitors and no profile applies by itself (nor does one while a change is being tested, on or off). A change still being tested counts down, and can be kept or undone in Studio or with `display confirm` and `display revert`; `display list` and `display unpersist` work too. Where each part of the shell shows, the brightness keys, the *External brightness* and *Software dimming* settings (on the page and in search) and the night light stay |
| **Input devices** | Studio → Input: keyboard layouts and their bar labels, key repeat, Num Lock, mouse and touchpad, plus `input layouts`. Switched off or removed, your devices behave exactly as before, with the settings still in Mandara's drop-in; the page offers the plugin and lets go of the layout catalog. The cursor's card stays |
| **Default apps & startup** | Studio → Applications → Defaults and Startup: which app opens each kind of file and link, and what starts at login, plus `apps defaults`, `apps default set` and `apps autostart`. Switched off or removed, your default apps and startup entries stay as they are and still start at login; Studio stops reading them. Installed apps and the terminal, file manager and browser Mandara opens stay |
| **Automations** | Studio → Power & Idle → hooks: run your own commands when something happens (lock, sleep, wallpaper, Wi-Fi, battery and more) or after app themes are written, plus `hooks`. Switched off or removed, no new hook runs and the shell stops listening for their events. Of a hook already running, the current step finishes within its time limit and the remaining steps of its skill are dropped. Your hooks stay saved for when you switch it back on. Idle commands, locking and Offline mode aren't hooks and carry on |
| **Users** | Studio → Users: the people who use this computer, with their accounts, photos, passwords and automatic login. Switched off or removed, no account changes; the page offers the plugin, and Studio forgets the accounts it read and closes its connection to AccountsService |

See [Connected plugins](integrations.md) for setup, API keys and privacy.

The desktop widget plugins draw nothing until you place one of their
widgets (Studio → Desktop → Widgets, or right-click the desktop → Add
widget); switching one off hides its widgets until you switch it back on.
Each has its own Dux icon tile and a native store preview; screenshots of the
widgets themselves are in [Your desktop](desktop.md#desktop-widgets).

**Sidebar cards** come from Quick settings, Weather, Notifications, Media,
Audio, Resources, To-do, Notes, Pomodoro, Feeds and Reddit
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
launcher and session menu are core and stay on.

Mandara is **composable, not minimal**: a fresh install turns on a calm,
complete desktop (workspaces, active window, clock, keyboard layout and
language, network, Bluetooth, audio, tray, notifications, power, resources,
quick settings, media, weather, wallpaper, screenshot and clipboard, plus
the core launcher and session menu) and everything else ships
switched off: the dock, mini stats, screen time, the wallpaper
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
doesn't redraw on samples at all. Media is a compact pill of artwork and
transport (its title inside the pill with `bar_title`); Audio and Power
show their volume and charge beside the icon (`bar_level`,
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

## Equalizer

The **Equalizer** plugin (opt-in) shapes everything you hear with ten bands
(31 Hz to 16 kHz, ±12 dB) and a preamp. It needs only PipeWire: no separate
effects app.

- **Presets.** Flat, Bass boost, Vocal, Night (softer lows and highs for
  late listening), Treble boost, Loudness, Rock and Laptop speakers are built
  in.
  Moving a band on one of them makes it *Custom*; save that as a preset of
  yours, then rename, delete, import or export it. An output can have its
  own preset (headphones and speakers rarely want the same curve), so
  switching outputs switches the curve.
- **The panel.** A poster for the curve you hear. The header's power pill
  turns the equalizer on or off, and the giant *active preset → strongest
  gain* line sits over a primary strip carrying that band, the effective
  preamp and the live response curve. *All presets* opens a grouped,
  scrollable page — Built in, Custom, Yours — where tapping a curve applies
  it at once, with the per-output *Own preset* switch below and *Done* or
  the back pill returning home. The ten upright Material 3 Expressive
  sliders drag and take arrow keys (0.1 dB; Shift for 1 dB); each band keeps
  its dB above and Hz below. *Automatic preamp* (on by default) lowers the
  level by the curve's highest point, so a boost never clips; switch it off
  to reveal the manual preamp slider. Closing the panel returns to the home
  poster. Right-click the bar icon turns the equalizer on or off.
- **Studio → Audio & Media → Equalizer** holds the same switches, the
  per-output presets and your presets (save, rename, delete, import and
  export). The launcher finds it by name or by words like *bass* and *eq*,
  and offers to switch the plugin on when it's off.
- **How it runs.** While it's on, Mandara starts a small `pipewire -c`
  process with PipeWire's filter-chain module and its built-in biquad
  filters (a low shelf, eight peaking bands and a high shelf, plus the
  preamp). It adds an output named *Mandara Equalizer* that plays to your
  real output, and makes it the default; the volume keys still change the
  real output. Turning the equalizer off, or quitting the shell, gives the
  default back, waits a moment for your apps' sound to follow it (so
  players keep playing), then stops that process. The process can't outlive the shell
  (it gets SIGTERM when the shell goes), and a leftover from a crash is
  cleaned up at the next start. Its config lives in
  `$XDG_RUNTIME_DIR/mandara/`; nothing is written to `~/.config/pipewire`.
- **Live changes.** Presets and bands apply at once (`pw-cli set-param`),
  without a gap in the sound; plugging in or switching outputs restarts the
  process on the new output. If it stops unexpectedly it is restarted after
  1, 2, 4, 8 and 16 s, then a notification says it gave up; like an
  unplugged output, a crash may pause what was playing.
- **When it can't run.** Without the `pipewire` program the equalizer stays
  off and says so. The filter-chain module and its biquads come with
  PipeWire on most distributions; where they're split out, `mandara install`
  adds them (Arch `pipewire-audio`, Alpine `pipewire-filter-graph` and
  `pipewire-filter-graph-builtin`; `pw-cli` comes from Fedora's
  `pipewire-utils` and Alpine's `pipewire-tools`).
- **Resources.** Off (as shipped), nothing runs and nothing is kept. On,
  the shell keeps one small worker thread, and the audio work happens in
  the separate PipeWire process.

### Preset files

Exported presets are small TOML files named `<name>.equalizer.toml`
(at most 16 KiB; unknown keys are refused):

```toml
# Mandara equalizer preset (docs/plugins.md#equalizer)
format = "mandara-equalizer-preset"
version = 1
name = "Warm speakers"
preamp_db = -4.0
bands_hz = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]
gains_db = [4.0, 3.0, 1.5, 0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0]
```

`gains_db` holds ten gains from −12 to 12 dB, `preamp_db` −24 to 6 dB (used
when automatic preamp is off), and `bands_hz` is optional but must list
the ten bands above when present. Names are up to 48 characters, can't be
a built-in preset's name, and an import whose name you already use gets a
number added. Settings live in `[plugins.settings.equalizer]`
([configuration](configuration.md)). Commands: `mandara msg equalizer …`
([commands](commands.md)).

## Radio

The **Radio** plugin (opt-in) plays internet radio in pure Rust: MP3, AAC
and Ogg Vorbis streams, `.pls` and `.m3u` playlists and redirects, with the
song title the station sends (ICY metadata). It plays to your sound server
as "Mandara Radio" and offers itself to media keys, the media panel and
other apps' controls (MPRIS), so the media island and the lock screen show
what plays.

- **Stations.** It ships about seventy stations on thirteen shelves (News,
  Talk, Pop, Rock, Jazz, Classical, Electronic, Lo-fi & chill, Ambient,
  World, Arabic, Qur'an recitation and Kids). Every one is a public, free
  stream, and each was checked to connect and play on the date in the
  source (`mandara-services/src/radio/station.rs`). Search them by name,
  shelf, country or language, tap the heart to keep favourites (reorder
  them with *Reorder*), and add your own by address in the *Add* tab:
  Mandara listens for a moment first, so a station that wouldn't play is
  never saved.
- **The panel.** A large now-playing card (the station's art, a live
  badge, the title, format, bitrate and buffer health, and a level meter),
  previous / play / next, a favourite button, a sleep timer that fades the
  sound out, and the volume slider in your chosen slider design.
- **The bar** shows the station's art, a live dot and the title, which
  scrolls only when it doesn't fit and stays still with reduced motion.
  Right-click it to play or pause.
- **The sidebar card** is a compact player: the station's art, what plays
  with a live dot, a favourite heart, previous / play / next through your
  favourites and the volume in your slider design. Put it on any sidebar tab
  in Studio → Bars → Sidebars → **Tabs** (or
  `mandara msg sidebar tab …`).
- **The directory** (off until you switch it on) searches
  [radio-browser.info](https://www.radio-browser.info) from the *Stations*
  tab. Nothing is sent until you press its search button; results are kept
  for ten minutes, then forgotten.
- **When it drops.** A stream that drops reconnects on its own, waiting a
  little longer each time, up to the number of tries you set; a wrong
  address or an unsupported stream says why instead of retrying.
- **Resources.** Nothing runs until you press play. While a station plays,
  two threads stream and decode it through a buffer of a few seconds
  (sized from the station's bitrate, so it never grows); pausing or
  stopping ends them and frees the buffer. HLS (`.m3u8`) and Opus streams
  aren't supported yet.

Its settings (Studio → Plugins → Radio) cover the usual station and
resuming at login, volume per station, reconnecting and the buffer, the
sleep timer's length, notifications when the song changes, media keys, the
bar item's style, the scrolling title's speed and width, the station art's
colours, the level meter and stream details, which shelves appear, and the
directory. Your favourites and stations live in
`~/.local/state/mandara/radio.toml`. Commands: `mandara msg radio …`
([commands](commands.md)).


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
   folder holding `plugin.toml`, `plugin.wasm` and, optionally, `locales/`, `assets/`
   and `icon.png`.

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
