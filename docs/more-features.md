# Everything else

This page collects the built-in tools that have no page of their own. They're
organised by topic, so you can find the one you need without reading through
everything else.

<table>
<tr>
<td width="50%" valign="top"><img src="screenshots/pomodoro.png" alt="The Pomodoro focus timer: a 25:00 countdown ring with start, reset and skip" width="100%"/><br/><sub><b>Focus timer</b>: Pomodoro sessions with a countdown ring.</sub></td>
</tr>
</table>

<table>
<tr>
<td width="33%" valign="top"><img src="screenshots/clock-agenda.webp" alt="Clock panel: the time with the week and day of the year, a month calendar with event dots, and the upcoming events from tomorrow on" width="100%"/><br/><sub><b>Clock and calendar</b> with ICS feeds and an agenda</sub></td>
<td width="33%" valign="top"><img src="screenshots/world-clock.png" alt="World clock with a meeting planner" width="100%"/><br/><sub><b>World clock</b> and meeting planner</sub></td>
<td width="33%" valign="top"><img src="screenshots/soundscapes.png" alt="Soundscapes: presets such as Corniche night and Rainy study, layers (waves, rain, wind, café murmur, fireplace and noise colours) each with its own volume, and a sleep timer" width="100%"/><br/><sub><b>Soundscapes</b>: mix ambient sounds for focus</sub></td>
</tr>
</table>

## Bar, sidebar, and panels

Every bar style (see [Shape it your way](desktop.md#shape-it-your-way)) can
sit at the top or bottom of the screen. At the bottom, panels spring upward.

Panels morph out of their pill, with clean concentric corners, a 1px specular
rim and anti-banding grain. On a display where you leave the bar off
(`[displays.surfaces.bar]`), there is no pill to come out of, so panels float
a frame gap inside the screen's edges, rounded on every side.

Each active tag or workspace gets its own liquid tag pill that stretches as it
travels. On MangoWM, neighbouring tags viewed together (right-click,
`toggleview`) melt into one shape with a soft waist, a smooth minimum of their
distance fields, and one Oklab gradient runs across them all. River's tags
work the same way. Next to them, MangoWM shows the tag's layout, Umbriel the
active workspace's own layout, Sway its container layout and River its layout
generator (click to cycle), plus a badge for a non-default keymode, keybind
submap or binding mode.

The sidebar has Overview and Notifications tabs, quick settings, weather
(animated sky), media, Pomodoro, to-do, notes, sound and more. It opens on
hover or Super+B and sits left or right, with the power dock taking the
opposite edge. There are three modes: **Float** over your windows, the
smoothest option because opening it never re-tiles them; **Push**, which
moves windows aside while it's open and gives the space back when it closes;
or **Pinned** open with its space reserved.

For bar behaviour, the bar can auto-hide always, while a window covers it, or
only for fullscreen. It reveals with a spring from the screen edge and peeks
on workspace switches. Empty space is click-through. You can have per-display
bars and an optional overlay layer so the bar stays above fullscreen apps.

Hot corners can open the launcher, overview, sidebar, power menu,
notifications, wallpapers, lock or any command, with a dwell delay. You can
also turn on rounded screen corners, drawn on the existing shell surface with
no extra GPU surfaces. A corner fires once per visit, never on a fly-by, a
drag or a click, and not over fullscreen apps unless you ask. Closing the
launcher it opened with the pointer still there doesn't reopen it.

While hot corners are on, the compositor's own hot corner (MangoWM's hot
area, Niri's overview corner) is switched off in the drop-in so the two never
fight. On MangoWM, Studio → Compositor can point Overview at the classic
packed-card overview or at MangoWM 0.19+'s workspace overview (all /
occupied / scrolling).

Main menu theme cards preview each theme’s surfaces and accents. Home cards
share the menu’s pattern, surface and shadow choices with action tiles;
profile cards keep their wallpaper treatment.

## Clipboard history

Clipboard history keeps pins that survive clears. It has size and image
limits, per-app exclusions (password managers), clear on lock / after N
hours, and keep-copies-from-closed-apps.

Copies are sorted by kind as you copy. Each copy is recognised once, off the
UI thread, and the kind is saved with it: plain text, links (shown by their
site), Markdown (rendered), code with a best-guess language (Rust, Python,
JavaScript, TypeScript, Go, C, C++, Java, Kotlin, C#, PHP, Ruby, Lua, Nix,
shell, PowerShell, Dockerfile, SQL, JSON, YAML, TOML, HTML, XML, diffs), CSS
rules and declarations, colour values (`#hex`, `rgb()`, `hsl()`, `hwb()`,
`lab()`, `lch()`, `oklab()`, `oklch()` and Hyprland's `rgba(rrggbbaa)`, drawn
as a swatch), images (screenshots told apart by their size, the tool that made
them or the app you copied from) and files copied in a file manager (icon,
name and folder; pasting them back works in file managers too). Short
all-digit hex like `#123` stays text, since it's usually an issue number.

The panel is a poster. One giant word names what is showing (`Code → 7`),
and a primary strip spotlights the newest copy — what is on your clipboard
right now — with its age, what it holds and how big it is. Pressing Arrow
Up or Down springs the strip to the row the keyboard is on, which fills
primary as it settles.

Chips filter by kind, pins or a collection, and the search box matches text,
kinds, languages, sites, apps and collection names. Collections are your own
groups. The folder button on an entry adds it to one (or makes a new one). A
right-click on a collection's chip renames it, and the pencil and trash next
to its title rename or delete it while its entries stay in the history.
Collected entries survive clears like pinned ones. Collections are saved in
`~/.cache/mandara/clipboard/collections.json`, even when the history itself is
kept in memory only.

In Studio → Plugins → Clipboard, you can set _Filter by kind_ (the chips),
_Preview lines_ (lines of code, CSS and Markdown a row shows, 0 = one line)
and _Entries in collections_ (how many are kept).

Alt+V opens the clipboard history (as does Super+Shift+V). Start typing
anywhere in the panel to search it. Down or Tab moves from the search
field to the list. Arrow Up and Down
move through the list, turning the page when they reach its end. Enter copies
the selected entry (or pastes it, where the panel is set to paste), and the
wheel turns pages. Fast wheel movements can turn several pages at once, and
partial movement carries over to the next event.

Clipboard history uses the shared Wayland data-control watcher on both
ext-data-control (including KWin) and wlr-data-control compositors. Turning
the plugin off stops its watcher even when nothing is being copied.

<table>
<tr>
<td width="50%" valign="top"><img src="screenshots/clipboard.webp" alt="The clipboard panel: filter chips, a pinned OKLCH colour, a note, a link shown by its site, a CSS rule in monospace, an image thumbnail, rendered Markdown and a hex colour swatch" width="100%"/><br/><sub><b>Clipboard</b>: every kind shown the way it looks best</sub></td>
<td width="50%" valign="top"><img src="screenshots/clipboard-collection.webp" alt="The clipboard filtered to the Palette collection: two colours with their swatches, hex and OKLCH" width="100%"/><br/><sub><b>Collections</b>: a palette kept together, with rename and delete</sub></td>
</tr>
</table>

## On-screen displays, privacy, and notifications

On-screen displays cover volume, microphone, output device, brightness,
keyboard backlight, layout, Caps / Num / Scroll Lock, power mode, do not
disturb, night light, now playing, privacy and your own scripts (`osd show`).
Each one is switchable. You can make them horizontal or vertical, and scale
and offset them.

Privacy indicators show a bar chip and a pill when an app uses the microphone,
camera or shares the screen, with the apps listed.

Notification bodies use an advertised default action and can bring the
identified application forward. When there is no action, an exact desktop
entry or an unambiguous installed-app match can open the application.

## Calendar, time, and place

The clock panel opens with a compact header: a page-a-day tile and the weekday
of the day you have selected, with its week and day-of-year (or how far away
it is), and the time at the end of the row. Picking another day updates the
header to match it. Below it sits a month you can page through. You can use
the arrows, **Today**, the scroll wheel, a click on any
day, or the keyboard (arrows by day and week, Page Up / Down by month, Shift
for a year, Home for today). Months slide in on a spring. Today is filled, the
selected day is ringed, and weekends and the neighbouring months' days are set
apart.

Pick a day to see its events. Today shows what's coming up, with the event in
progress marked. You have optional ISO week numbers and your weekend days
(Studio → Date, time & location). The whole panel mirrors in Arabic. `calendar goto`
and `calendar day` do the same from a script.

You can subscribe to ICS feeds (`https://` / `webcal://`) or local `.ics` files
and folders. Events show as dots in each calendar's colour and in the clock
panel's agenda, with reminders as notifications (the events' own alarms or a
lead time). It uses a pure-Rust RFC 5545 parser with recurring events.

For date and time formats, you can use custom strftime patterns for the bar
and lock screen. You also get leading zeros, ISO week numbers, and a separate
date-name locale.

Weather uses one location. You can type it, look it up by
city name, or find it on request via GeoClue or one IP lookup (never on its
own). The weather
refresh interval, wind unit and bar extras are configurable.

Time zone and internet time are in Studio → Date, time & location. You set the
system time zone and switch network time on or off there (it asks for your
password). If your clock's time zone doesn't match your location's, Studio
tells you and fixes it in one click, since a wrong zone puts the bar and the lock
screen off by an hour.

## Media and capture

The media panel shows synced lyrics from lrclib.net, with a karaoke glow in the
album-art colors, Arabic lines right-to-left, cached offline. The panel keeps
one size while lyrics load, are missing or fail, so its controls never move
under your pointer. When non-MPRIS apps or Steam games play unmuted audio
without a media player, the panel also shows a **Live audio** spectrum synced
to the active output sink.

Screenshot studio captures a region, window or screen, or **All displays** in
one image with monitor positions and different scales preserved. KWin uses its
native ScreenShot2 service. You can drag a corner or edge handle of a region
to resize it, or drag inside it to move it (mouse or finger). A press outside
starts a new one. Capture tools also offer arrows, boxes and circles, and **pixelate or
blur** over anything private (the preview shows the real effect, and it is
baked into the copied and saved image); copy, save or clipboard-only;
**copy text (OCR)**, offline and pure Rust (PP-OCRv5); and **screen
recording** (below). In **Window** mode you can
include several windows in one capture. Click each window to select it.
Click again to deselect it. Press Enter, or choose Copy or Save, when the
set is right. Gaps between the selected windows are transparent in PNG.
Starting the timer (T) clears the picks.

During snipping, **Esc closes the tool** by default. You can set
`escape = "toolbar"` in Studio → Plugins → Screenshot to pause to the compact
toolbar instead. Click **Pause** on the toolbar to leave snipping without
closing the tool. The frozen frame goes away and a compact toolbar stays (Esc
closes it too), so you can open a bar panel first, then pick **Capture now**
or **Capture in 3 s**. The countdown is never in the frame, and Esc cancels the
countdown back to the compact toolbar even when `escape = "close"`. The
toolbar moves between the top and bottom edge with one click (or M), and
`mandara msg screenshot region --delay 3` runs the same countdown from a
keybind (Esc cancels and closes it).

Screen recorder records in the screenshot panel: the display with the focused
window or one you pick, an area, or the focused window. It records with
**GPU Screen Recorder** (encoded on the graphics card) or **wf-recorder** when
one is installed. Otherwise Mandara's built-in encoder records AV1 in WebM,
with no sound. Studio → Plugins → Screenshot shows which recorders are
installed and what each can do. There you set the resolution (native, 1080p,
1440p, 4K), frame rate (24–120), codec (H.264, HEVC, AV1), quality (low,
medium, high or a custom bitrate), format (MP4, MKV, WebM), sound (system,
microphone or both, from the devices you choose), a countdown (off, 3, 5 or
10 s; Esc cancels), the folder, the file name pattern and whether the folder
opens afterwards. A choice the recorder in use can't do is greyed out with the
reason.

While recording, the bar shows a red dot and the time (a pause sign while
paused). Click it to stop, or right-click it for pause / resume and muting the
microphone. GPU Screen Recorder and the built-in encoder can pause, while
wf-recorder can't. You can start a recording from the launcher or a keybind
with no Screenshot chip in the bar, and _Recording indicator_ still shows it:
a small floating pill on the display being recorded (time, pause and stop), or
the chip coming out in the bar until the recording ends. Drag the pill to any
corner of the screen and it snaps to the nearest one and stays there next
time; Studio → Plugins → Screenshot → _Pill corner_ sets it too. The panel
lists your last recordings with their length and size, so you can play them,
show them in the folder or move them to the Trash. Every action is a command
(`record toggle`, `record pause-toggle`, `record window`, …) you can bind to
keys in Studio → Keyboard shortcuts.

Region, window and screen captures follow the focused output, including
displays at negative layout coordinates.

## System tools

Process hunter finds any process by name, command line or PID, and you can end
or force-kill it. CPU and memory are live. CPU is a share of all your cores (as
in Resources), so a busy build reads as a percentage of the whole machine
instead of several hundred percent of one core. The shared CPU capacity
follows online CPUs even under a process affinity or quota limit. Grouped
totals stay within 100%, and hot-process highlighting uses that same host-wide
capacity.

Drives is a UDisks2 storage panel with usage rings, filesystem and encryption
badges, mount / unmount, open in the file manager, LUKS unlock from an inline
passphrase sheet and one-click _Safely remove_ (unmount → lock → eject or
power off), all through the polkit dialog. The chip pulses and a notification
appears when a drive is plugged in.

The containers panel covers Docker and Podman over their Unix-socket APIs,
using a small pure-Rust HTTP/1.1 client. You get a running count in the bar,
compose projects grouped, live CPU and memory, uptime, ports and health, plus
start, stop, restart, pause and a logs view.

The services panel covers systemd units of the system and your session. A coral badge
appears when units have failed. You get search and filters, state pills, start
/ stop / restart / enable / disable (system units ask through polkit) and each
unit's recent journal (read with `journalctl`).

Resources shows CPU, memory and every GPU (load, VRAM, shared memory, temperature, clock),
plus component temperatures in °C or °F, set by the global _Units_ setting
that the weather follows too.

## Power and session

The power panel has two styles (Studio → Power & idle → _Power panel
style_). **Classic**, the default, shows the power-profiles-daemon profiles as
cards (Performance / Balanced / Power saver, each with a one-line
description), the apps holding a profile and the "performance degraded"
reason. Then each battery is a card: a dotted charge ring, state, rate in
watts and the time estimate, health (full vs design capacity), cycles and
capacity (a dash where UPower doesn't report them), the temperature when
reported, charge-history bars from UPower and the charge limit (a switch where
UPower can change it, read-only otherwise). **Modern** keeps the charge ring
and its end marker smooth at normal and fractional display scales. It leads
with each battery: a large charge gauge (the percentage and its state inside),
the time left, then health, capacity against the design capacity and the
chemistry when UPower reports them, and a charge-history graph (hidden when
UPower keeps no history). Below the graph, the profiles your daemon offers
form one segmented switch, followed by the charge-limit switch (only where
UPower can change it). The technical readouts UPower reports (rate, energy,
voltage, cycles, temperature, the CPU scaling and platform drivers, a charge
limit set by the firmware) wait in a collapsed _Details_ fold. Classic names
no CPU driver at all.

Both styles read the charge history only while the panel is open. They list
peripheral batteries, scroll on short screens, and on desktops show
_No battery_ beside the profiles. Right-click the chip to cycle profiles. The
chip breathes gently while the battery charges (Studio → Power & idle →
_Pulse the battery while charging_; never with Reduce motion). You also get
low and critical battery alerts (notification and/or OSD, once per discharge),
a critical action (sleep, hibernate or shut down after a warning; plugging in
cancels), peripheral warnings with per-device thresholds, a profile per power
source plus power-saver at low battery, "fully charged" notices and a coral
pulse on the chip while critical. _Hide when charged_ (Studio → Power) takes
the chip out of the bar while the battery does nothing. It's plugged in and
neither charging nor discharging, so it's full or held at a charge limit. The
chip stays there when it charges or runs on battery.

Idle and sleep settings are opt-in in Studio → Power & idle. It runs fade → lock →
screens off → sleep with separate mains and battery timeouts. Mandara reads
idle state from the compositor (`ext-idle-notify-v1`, so a fullscreen video's
inhibitor counts) and switches screens with `wlr-output-power-management`
(Niri / Hyprland / Umbriel / Sway IPC as fallback). _Keep awake_ (also for N
minutes) holds it all back. Playing media holds back screens-off and sleep but
never the lock. Screens go dark sooner on the lock screen. Your own commands
run after N idle seconds, with a resume command.

You can lock before sleeping (a logind delay inhibitor waits until the lock is
really up), on lid close, at login, with an optional grace period after
automatic locks. Sleep can be suspend, hibernate, suspend-then-hibernate or
hybrid.

The power menu editor lets you pick and order the entries (lock, log out,
sleep, hibernate, restart, shut down, soft restart, firmware setup, any
boot-loader entry, restart Mandara, your own commands), rename them, and show
them as the edge dock, a grid or separate cards floating in the middle of the
screen (in a row or a column that wraps when there are many,
`session_menu.cards_layout`). You also get number-key shortcuts and
hold-to-confirm for everything that ends the session.

The dock opens on either screen side (by default the one opposite the sidebar)
or at the top or bottom center. There it joins an edge-frame bar, opens as a
card beside a floating bar, or hangs from the screen edge when the bar is
elsewhere. A bottom dock keeps the menu in a card above it
(`session_menu.position`).

<table>
<tr>
<td width="50%" valign="top"><img src="screenshots/session-menu-top.webp" alt="The session menu at the top centre: a column of round buttons (lock, log out, sleep, restart, shut down) hanging from the bar, joined to it with curved corners" width="100%"/><br/><sub><b>Top centre</b>, hanging from the bar</sub></td>
<td width="50%" valign="top"><img src="screenshots/session-menu-side.webp" alt="The session menu as a column of round buttons docked to the screen edge opposite the sidebar" width="100%"/><br/><sub><b>Side</b>, the default</sub></td>
</tr>
</table>

## Automation, updates, and offline mode

Hooks run a command when something happens: started, wallpaper / colors /
light-dark changed, app themes written, locked / unlocked, idle / resumed,
screens off / on, before sleep / logout / restart / shutdown, plugged in /
unplugged, battery level / low / critical / full, power profile, Wi-Fi and
Bluetooth on / off. Commands run directly (no shell unless you write `sh -c`),
with event details only in `MANDARA_*` environment variables and a time limit.
`mandara:<command>` and `skill:<name>` run Mandara commands and launcher
skills. Per-template post-hooks run after app theme files are written.

Offline mode is in Studio → Privacy. Mandara makes no network requests of its
own (weather, lyrics, album art, Wallhaven, marketplace, public IP, update
news, downloads). App templates need none either: their catalogs ship inside
Mandara.

Mandara checks pacman (`checkupdates`), the AUR (paru / yay), APT, DNF,
Zypper, XBPS, apk and Flatpak read-only every few hours (3 h by default). You
get a count badge, old → new versions by source and the latest Arch news.
_Update_ installs them right in the panel, with live progress and Mandara's
own password dialog. On NixOS the panel manages generations
([System updates](apps-and-updates.md#system-updates)).

## More panels

The color picker is an eyedropper over a frozen frame of the screen with a
magnifier loupe (pixel grid, crosshair, live HEX; arrows nudge a pixel, scroll
zooms). Picked colors keep a history of swatches with HEX, RGB, HSL and OKLCH
(one click copies), an OKLCH tonal ramp and WCAG contrast against white, black
and your theme surface.

Soundscapes is an ambient mixer synthesized live in Rust, with no audio files:
Corniche sea waves, rain, wind, café murmur, a crackling fireplace and white /
pink / brown noise. Each layer has its own volume, plus master volume,
presets (_Corniche night_, _Rainy study_, _Deep focus_, _Fireside_) and a sleep
timer that fades out. It plays as "Mandara Soundscapes" in your mixer, and its
audio thread runs only while sound is playing.

World clock lists cities from a curated list (with Arabic names: الإسكندرية,
القاهرة, مكة المكرمة…) or any IANA time zone, with offsets, sunrise / sunset
and a 24-hour daylight strip. A meeting planner slides every clock together
and underlines each city's working hours.

Network speed shows live download / upload in the bar, sampled only while
it's on screen. The panel adds 60 s and 10 min graphs, per-interface rates,
local and public IPs, session totals, and an optional Cloudflare speed test
that runs only when you press its button.

Authenticator keeps TOTP / HOTP 2FA codes (SHA-1 / 256 / 512) in your keyring
through the Secret Service, never in plaintext on disk. You can add an account
by pasting an `otpauth://` link or scanning a QR code from part of the screen.
Codes show countdown rings, and you click one to copy it. The copy is hidden
from clipboard history and cleared after 30 s.

The bar includes a language switcher & keyboard layout.

Screen time is opt-in and charts your days per app, with gentle limits.

## Sign-in, tray, brightness, and displays

Authentication dialogs come from a built-in polkit agent that asks for your
password when an app needs administrator rights. If another agent is already
running, Mandara leaves it alone. You can turn it off in Studio → General.
Preview it with `mandara msg polkit demo`.

System tray makes Mandara the StatusNotifierWatcher (or a host of an existing
one). App icons sit in the bar, and their menus open as styled panels with
submenus, check and radio items. Left-click activates, middle-click is the
secondary action, and the wheel scrolls. If you turn off _App icons in the
bar_ in the plugin's settings, the bar keeps one arrow instead (the tray box):
clicking it opens the panel that lists every app, and each menu opens from
there.

Brightness is a slider in the sidebar's quick settings (also available as a
sun-and-percentage chip if you add _Quick settings_ to your bar items;
scroll over the chip to change the brightness). The
laptop brightness keys work out of the box (`mandara msg brightness up|down`
through logind, no root needed; a key your compositor config already binds is
left alone). External monitors follow over DDC/CI. Each screen's brightness is
remembered, and put back when the shell restarts, after a reboot or on waking
from sleep (many panels reset when they lose power); Mandara keeps retrying
while a monitor wakes, so an external screen comes back to its saved level
instead of staying at its default. _Remember brightness_ in Studio → Displays
turns that off.

With software dimming on, the slider tints the software range and marks where
it ends. The label beside it says how much of the dimming is overlay-based, and
a line under the track gives the software range. That range is three times the
hardware floor: with a 1% floor the backlight stops at 1% but the slider
reaches dark gradually through 0–3%.

Displays and night light let you arrange monitors, change modes with a
keep-or-revert countdown, save profiles that switch on hotplug, and choose
which displays show the bar, dock, OSDs, notifications and wallpaper. You can
warm the screens from sunset to sunrise (`mandara msg nightlight toggle`).
