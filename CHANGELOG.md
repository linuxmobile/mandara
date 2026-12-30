# Changelog

What changed in each Mandara release, written for the people who use it.
Newest first. `mandara changelog` prints it in a terminal, and Studio →
About → What's new shows it too.

## Unreleased

Redesign every panel in the poster language — the launcher search as a giant word, the clock day, weather, notifications, clipboard, network, sound, brightness, Bluetooth, the equalizer and the system tray as posters with one hero and separated pill rows, and the Translator as a poster window with a sheet picker — give the session menu a Poster style, make the on-screen displays a travelling wave, connect Google, CalDAV and local calendar accounts in Studio, dim the panel and external monitors separately from the bar, complete a command line with Tab in the launcher, show your live OpenCode sessions, turn your system into a poster window, and fix desktop clocks freezing while a minimised window sat on the workspace, night light staying warm after sleep, panels staying open on the monitor you left, log spam from zero-size icons, and keystroke caps naming keys from the US layout instead of your compositor's, and overlays stuck on the wrong display instead of following your cursor.

### New

- **44 weather widgets.** The desktop weather collection now offers 44 Material 3 Expressive styles, from the weather clock bar and hourly, daily and weekly forecasts to air quality, UV, sunrise and sunset cards, moonphase, wind compass and bento layouts. Every style paints its own tonal card, fits long text and mirrors in right-to-left languages, and shape accents use the `gpui-m3` M3E shape library. Live widgets also read wind direction, UV index, pressure, precipitation and air quality from the weather service. Only the Vertical Forecast Tower's wave moves on weather cards, at Material's 30 fps with millisecond-accurate timing, and holds under reduced motion or the card's Animate switch; the sunrise and sunset layered M3E cookie fans are static.
- **Productivity widgets.** Five new desktop cards join the gallery under Desktop productivity: Clipboard, Focus Session, Color Code, Paste and Pomodoro. They follow your active theme tokens and live data (clipboard history, the picked color and the shared Pomodoro timer), the Focus Session wavy progress travels at Material's 30 fps while visible (even paused), and their buttons show hover and press state layers, click ripples and a pointer cursor.
- **Widget shapes use the M3E library.** Every painted widget cookie and badge now uses `gpui-m3`'s smooth Cookie4/6/9/12 outlines and Material 3 Expressive shape library: the sunrise and sunset Cookie12 fans, weather and countdown tiles, stats badges, productivity buttons, widget plates, calendar markers, dials and GitHub cells. Weather cards use the shell's Material weather icon glyphs for sun, cloud, rain, snow, fog, thunder and moon instead of painted shapes.
- **Widget-specific settings.** Studio's Weather and Productivity cards now show only the content controls their layout actually paints: weather place, condition, details, high and low, precipitation, next event, updated time, forecast days and Animate where the layout has a wave; clipboard rows, saved count and copy buttons; Paste's Text and Link rows; Focus Session's phase label, round count, progress line and motion; Color Code's format, copy and eyedropper buttons; and Pomodoro's time display and fill side. Irrelevant rotation, mirror, colour, effect and empty Content controls are gone, and painted widget text follows Typography's Google Sans Flex roundness setting.
- **Native plugin previews.** Studio's plugin cards, Discover hero, product pages, gates and Community cards no longer show painted cover banners: each shows a small M3 Expressive preview drawn from your palette and its Dux icon tile. The binary no longer embeds plugin cover images.
- **scroll and dwl join the supported compositors.** scroll is followed over its Sway-like socket and config with `scroll --validate` checks, while dwl reads its tags from the program it starts or its `ipc` patch. Both are available in `mandara setup` and `mandara install`, and Studio explains the settings they keep in their own files.
- **Jay and Pinnacle join the supported compositors.** Jay is followed over Wayland protocols, with setup lines for its config and a private config check; Pinnacle is followed over its gRPC socket, including tags, windows, shortcuts and reconnect after config reloads. Both are available in `mandara setup` and `mandara install`.
- **Six more plugin switches.** On-screen displays, Displays, Input devices, Default apps & startup, Automations and Users can now each be switched off in Studio or with `plugins`, and the shell releases what they hold while their settings remain available where they still apply. Their artwork and Studio pages come with them.
- **Bar extras.** A right-click shortcuts menu in the bar, hover menus on bar edges, capsules under individual bar items without turning on the whole group, and a profile switcher switchable from behind the user chip.
- **In-Mandara updates.** Cargo-installed tools can be checked and updated from Studio's Update page and Update all runs without opening a terminal.
- **Keystroke visualizer.** A new opt-in plugin shows every key you press as Material 3 Expressive key caps: modifiers combine with the key, repeats stay separate or count on one cap, and typed letters can fold into one cap per word. It reads your keyboards through evdev without grabbing them, so your typing still reaches the app; the cap size, corner, opacity, position, display duration and Google Sans Flex axes are settings in Studio. Super+Alt+K shows it (with an OSD saying whether it is on), and `mandara msg keystroke toggle|show|hide|preview|clear|status` drives it too.
- **Every variable-font axis.** Text can now be drawn at any axis of a variable font, not just weight: width, optical size, grade, roundness, slant and font-specific axes, with the same fallbacks and per-style caching as before. Bubble chat's font settings use it.
- **Bubble chat.** A new opt-in plugin shows what you type in floating Material 3 Expressive chat bubbles. Super+Shift+B gives the bubble the keyboard without moving it from your window, and Escape or the same shortcut gives it back, with an OSD saying which. The font (Google Sans Flex's weight, slant, size and OpenType features), corner radius, opacity, width, position and display duration are settings in Studio. `mandara msg bubble toggle|show|preview|hide|focus|unfocus|clear|send|status` drives it too.
- **Material 3 Expressive color.** The palette generator now follows the full Material color system: all ten scheme styles, the complete role set (including the 2026 dim accents) for the Material widgets, and three contrast levels (Standard, Medium and High) in Studio. A theme's old high-contrast toggle is read as High.
- **Dux Icons, built in.** Your icon theme is now generated from your
  palette inside Mandara: apps sit on Material tiles, folders and file types
  take your colors, and the launcher and dock follow your theme live. The
  Icons page in Studio → Themes sets its shape, app and file styles,
  finishes and more, and can apply it to GTK, Qt and KDE apps too.
- **App templates come with Mandara.** The community and official app
  templates in Studio → Templates now ship inside Mandara, compressed, so
  the catalog opens instantly, works offline and never contacts another
  server. Templates you already enabled keep working as installed (the
  first update from the built-in catalog asks for a fresh review), catalogs
  you added yourself keep downloading as before, and your config keeps the
  built-in catalogs in the form older versions read.
- **Templates are folders now.** Studio's Your templates tab reads folders and
  git repositories of your own template documents instead of one TOML editor,
  and Template sources shows each catalog as a card with real inputs and an
  on/off switch.
- **Rays and Arc join the wallpaper picker**, the Rays fan now with thin air
  between its rays, a ring of air around a scalloped count badge and each
  ray previewing its wallpaper as the desktop shows it, and MP4, MOV and
  other video wallpapers now play after a one-time conversion to AV1. The
  new Equalizer brings ten bands, presets, a preset per output and
  automatic clipping protection, run by PipeWire.
- **Equalizer is a poster with a presets page.** The panel now opens on the
  active preset and its strongest band, with a live response curve and the
  preamp figure in the primary strip, ten upright Material 3 Expressive
  sliders that drag or take arrow keys, and a preamp row that reveals its
  slider when automatic gain is off. *All presets* opens a grouped,
  scrollable page (Built in, Custom, Yours) that stays one scroll region
  even with dozens of presets, with the per-output switch and Done pinned
  below. Every existing preset, command, Studio control and per-output
  setting works as before.
- **The launcher has a Poster look.** A fourth ready-made look (and a new
  Style choice in Studio) sets your word as the giant search field at the
  top of a poster card, with the result Enter opens right now on a bright
  primary strip under it and the rest as separated pills. Picking the
  Grid layout makes the icons the heroes instead, with no card behind
  them. Placement, sizes, grouping, hints, compact rows and every
  provider and command work as before, and settings that cannot apply
  under the current style now show locked in Studio with the reason.
  Existing setups keep their look until you pick Poster.
- **CI status is a poster with pages.** The panel now opens in Fetch's
  poster language: the overall state as one giant word (`Running →
  1 live`), a primary strip carrying the run that matters — ticking
  while it runs, job progress at its right — and one separated pill
  button per repository. Clicking a repository opens its page of runs;
  clicking a run opens its page with every job and the steps of the job
  that is running (or failed), fetched on demand in a single request
  and cached once the run finishes. ‹ pills go back, closing the panel
  returns to the overview, and the last check is kept on disk, so the
  panel opens instantly on last-known data instead of reloading.
- **Pin a live CI run to the bar.** When CI status is not in a bar, a live
  run's page has a **Pin to bar** action. A Material 3 Expressive chip
  shows the workflow, a spring progress ring (or morphing loader while
  queued) and the percent, and opens the run's page when clicked. When the
  run ends the chip disappears and the usual desktop notification fires.
  The shape loader keeps its steady 15 fps pace even when another window
  has focus, using a clock local to the chip instead of the shell's uptime.
  If CI status already has a bar widget, the pin action and chip stay off
  and nothing extra polls. `mandara msg ci pin <repo> <run>` and
  `mandara msg ci unpin` work from scripts too.
- **OpenCode Go keeps Sessions and Quota in separate tabs.** Tabs switch
  with a Material 3 Expressive spring slide and fade, while the selected
  pill glides between them. Sessions keeps the poster overview — the giant
  state word, the spotlight session's ticking clock and wavy context
  meter, and one pill per other session — and opens a session's detail as
  before. Quota keeps the plan poster with the three limits, and clicking
  a limit opens a scrollable usage report for 24 hours, 7, 30 or 90 days
  with list-price value, cache savings and hit rate, tokens by type, daily
  activity, top models and tools, plus each window's pace and projected
  run-out. Each range's report is cached in memory and on disk, so closing
  and reopening the report or switching ranges shows the last result at
  once while stale data refreshes quietly in the background. Live sessions
  also show again when OpenCode is served by a private local process
  started by another app, not only the shared service.
- **Network speed is a poster.** The panel opens at poster width with
  your current link as one giant word (`wlan0 → Wi-Fi`), the live
  download and upload rates on a primary strip with the peaks at its
  side, and every interface as a separated pill row. The mirrored
  history and the speed test keep their gauges and words, the totals sit
  in two cells, and every setting and `net-speed` command works as
  before.
- **Screen time is a poster.** The panel opens at poster width with
  today's total as one giant word (`Today → 3h 42m`), your top app on
  a primary strip, the last seven days as one chart, and your apps as
  separated pill rows — and the header now says which app is counting
  right now. A daily limit reads as the time left (or over) in one
  line, an app limit shows on its own row, and Pause and Resume sit in
  the footer. Every setting, notification and `screentime` command
  works as before.
- **Updates is a poster.** The panel opens at poster width with the
  pending count as one giant word (`Updates → 23`), the source with
  the most updates on a primary strip, and every source as a separated
  pill row you can expand to its packages, old → new versions with
  the changed part lit. The tile grid and the repeated counts are
  gone — each count and state is stated once — a running job takes
  over the strip with its progress, and Update all sits in the
  footer. On NixOS the generation becomes the giant word. Every
  setting, command and the bar chip work as before.
- **The system tray panel is a poster.** It opens at poster width with
  the tray's state as one giant word (`Attention → 01`, `Running →
  now`, `All idle → 02`), the running share as its figure, and every
  background app as a separated pill row with its own icon seated on
  its status shape. When an app needs your attention, a coral strip
  spotlights it and opens its menu in one click; a quiet tray needs
  no strip, so there is none. Each app's menu opens as its own page,
  exactly as before, and the bar icons, clicks, wheel scrolling,
  settings and `tray` commands are unchanged.
- **The desktop's right-click menu has a Poster style.** Beside the ring
  and the classic list, the menu can now open as a compact poster card
  at the click: the same items as pill rows in tonal groups, each with
  its icon on a pastel shape badge, the row under the pointer filled as
  the one primary pill. Add widget opens as pages (shelves, then kinds)
  inside the card instead of a flyout beside it, and the same goes for
  Edit desktop's own popups (a widget's menu, and adding a widget there),
  springing open at the click and between pages just like the menu.
  Items, order, custom
  programs, keybind hints, keyboard navigation and placement at screen
  edges work exactly as in the other styles; the ring stays the default.
- **The Clock panel is a poster.** The selected day is one giant word
  (`Saturday → 12`, its ISO week as the figure), and the ticking local
  time sits on a primary strip with the event in progress or next up
  today in its pill and today's event count at its right — the strip
  stays anchored on now whatever day you pick, while the giant word,
  calendar and agenda follow your selection. The agenda's events are
  now separated pill rows, each with its calendar's shape badge, and
  the way back to today sits in the header. Every setting, shortcut
  and `calendar` command works as before.
- **Notification popups are posters.** Each popup now opens with its
  app's name as a small-caps masthead beside the real app icon (a pastel
  shape badge when an app has no icon), the summary as one emphasized
  title, and its actions as separated pills. A critical notification
  wears a coral strip across its top that names it, instead of a faint
  wash, and hovering a popup now labels its paused countdown. The look
  applies in the joined-to-the-bar drawer and ink-bubble styles too;
  every popup setting — width, scale, timeouts, compact, privacy —
  works as before.
- **The notification center is a poster curtain.** The curtain that
  drops from the bar now opens at poster width with triage at its top:
  filter pills (All, Critical, Replies, In progress) carrying their
  counts for slicing the list, under a giant word carrying the
  attention count when something needs you (or the kept total when
  calm). An empty inbox closes with one giant word instead of a card
  saying the same thing three ways. Notifications sit in separated
  pill rows grouped by app — screenshot notifications preview the
  saved image in their row — with clear-all at the top in the header
  and do-not-disturb pinned in the footer.
  The sidebar tab takes the same pills and rows, and a
  joined-to-the-bar drawer gains a head strip with just its on-screen
  count. History, grouping, swipe, replies, rules and every
  `notifications` command work as before.
- **The Clipboard panel is a poster.** At poster width, the copy in
  focus gets a hero of its own kind: an image at full size, a link's
  domain as the giant word, code as a code block, a colour filling the
  card with itself. Pressing ↑↓ springs the hero to the row the
  keyboard is on, and that row then goes quiet, since the hero already
  states its age and size. Entries are separated pill rows with a
  shape badge per kind, counts live on the filter chips, and search,
  collections, the collection picker and paging all work as before.
- **On-screen displays have a wave.** The little pill that confirms
  volume, brightness and friends no longer carries a separate meter
  bar: its background fills with a soft travelling wave to exactly
  the level (flooded amber past 100%, dim grey while muted), the
  value is one big display figure, and each kind sits in its own
  shape seat. A low battery says so in its label instead of a pill.
  Every kind, position and setting works as before.
- **The Power panel is a poster** (the Modern style is now the
  Poster). The charge is one giant figure, emerald while charging
  and coral when critical, with the time left and the state under
  it. A primary strip spotlights the active profile, its hint in a
  pill and battery health with the capacity at its side, above
  three separated profile pills — an app holding a profile pins
  its pill. The charge history, the charge limit, peripheral
  batteries and the Details fold stay, each fact shown once. The
  bar chip, the `power` commands and every setting work as before;
  choose Poster in Studio → Power. A config that said "modern"
  now reads as Poster.
- **The Network panel is a poster.** At poster width, the current
  connection is one giant word with its signal (`Home-5G → 72%`), and
  the live throughput ticks on a primary strip — download big, upload
  in its pill, the band and interface at its right. Saved VPNs and
  nearby networks are separated pill rows (a shape badge per band, the
  strength over the band, a Connect pill), the connected VPN fills
  primary, and Disconnect and Turn on sit in the footer. With no
  connection, the strip spotlights the strongest nearby network
  instead. Every setting, command and the bar chip work as before.
- **The Sound panel is a poster.** At poster width, one output hero
  carries the device, its level and its slider together, with the live
  spectrum inside it only while something is playing. The microphone
  is one compact card with its level stated once, apps appear only
  when they are playing, and muting all sound turns the hero coral.
  Changing output or microphone still opens separated device rows
  (the current one filled, with a check). Every setting, command, the
  bar item and the sidebar card work as before.
- **The Brightness panel is a poster.** At poster width, the first
  display gets a light hero: its name and level stated once, on a card
  that brightens with the level itself, with its slider inside. Every
  other display — each external monitor over DDC/CI — keeps a compact
  slider card underneath. When a configured minimum is what stops the
  slider, the hero says so. Scrolling the bar icon, the brightness
  keys and the OSD still all agree, and every setting and command
  works as before.
- **The Bluetooth panel is a poster.** At poster width, the first
  connected device is one giant word with its battery (`WH-1000XM5 →
  72%`) spotlit on a primary strip — coral when its battery is
  critical — and everything connected, paired and nearby sits in
  separated pill rows with a shape badge per kind of device, the
  battery ring kept on connected rows, and Connect or Disconnect right
  on the row. The power switch, scan button, bar item, every
  `bluetooth` command and setting work as before.
- **Calendar accounts: Google, CalDAV and local folders.** Studio →
  Date, time & location gains account management above the calendar
  settings. Google connects through your browser (read-only; sign-in
  runs through the Noctalia project's broker, and only the refresh
  token is kept, in your keyring). CalDAV servers (Nextcloud,
  Radicale, iCloud and friends) are reached directly with an app
  password kept in your keyring or in a password file your config
  points at. Local folders read vdir trees recursively, the way
  vdirsyncer and khal lay them out. Network accounts sync 30 days back
  to 180 days ahead and keep their last good sync while the server is
  unreachable, so the clock panel and reminders keep working offline.
  Scripts gain `calendar add-google`, `add-caldav`, `add-vdir`,
  `connect` and `disconnect`; existing ICS subscriptions work as
  before.
- **The session menu gains a Poster style.** Studio → Power & idle →
  Session menu → Style now offers **Poster** beside Edge dock, Grid and
  Cards: one centred poster card in Fetch's language — arch badge, mono
  eyebrows, your name, battery — where every action is its own separated
  pill button. Lock, Sleep and Log out are big tonal buttons, Restart and
  Shut down sit under their own eyebrow, and everything else (Hibernate,
  Soft restart, custom commands…) steps back as smaller outlined buttons.
  The selected action is the one filled button, corners morphing from
  pill to rounded with a checkmark, and its consequence is spelled out in
  the line underneath. Hold-to-confirm, number keys and Selected on open
  work exactly as in the other styles.
- **oo7 unlocks at login too.** Studio's Keyrings & passwords card and
  `mandara greeter keyring-unlock` now recognize oo7 (`pam_oo7.so`) next to
  GNOME Keyring and KWallet, so systems that use oo7 as their Secret Service
  daemon see it detected, set up and removed like the others instead of
  "no keyring PAM module is installed".
- **The stacked desktop clocks interlock with a cut, and their digits round.** On the classic clock and the stacked-digits clock, the front digits now cut the ones behind them along their own contour, so the wallpaper shows through the gap where they overlap instead of one digit painting flat over the other. The digits tuck closer than before so the cut reads clearly. A new **Rounded numerals** slider in Studio softens the digits' corners (through Google Sans Flex's roundness axis, soft by default); set it to zero for square corners.
- **Wavy progress glides and travels.** In the Wavy progress design, progress bars now glide smoothly to each new value — the wave extends, settles and flattens instead of jumping — in session context meters, downloads, installs and updates, and the media panel's seek line and now-playing squiggle glide with the playhead the same way. And the wave itself keeps traveling toward the start while one is on screen, even when its value stands still. Usage gauges (disk, VRAM, battery levels) stay still, as they should. Reduced motion keeps every change instant and still.
- **OpenCode Go shows your live sessions.** When OpenCode runs locally,
  the panel leads with what your sessions are doing right now: the busiest
  session as a hero card, the rest as a list — running, waiting for a
  permission, or done. Click one and the panel becomes that session, with
  a back button to return: its live state, how much of its context window
  is used and by what, its tokens, and what it would cost at the model's
  list prices beside what was actually billed. The bar chip gains a
  running count, and the plan meters sit below, as before. Without a
  local OpenCode service the panel falls back to the saved-key meters.
- **Sections unfold instead of snapping open.** Studio's collapsible
  sections now grow and fold with the same spring morph as a bar panel,
  chevron turning as they go, and the sidebar groups, editors and
  disclosures across Studio and the shell do the same. Segmented choices
  (the weekday, the units, and every similar picker) morph their chosen
  pill instead of swapping it in a frame. Turning on reduced motion
  keeps all of this instant, as before.
- **Icons are Material Symbols now, and the default font ships with Mandara.**
  Every hand-drawn symbol (wifi tiers, volume, media transport, weather,
  session actions and more) is now a Google Material Symbols glyph, drawn in
  the same tinted style as before; a few bespoke symbols (the crescent, brand
  marks, tiling layouts) keep their hand-drawn shapes. Google Sans Flex is
  the default interface and display face everywhere — it and Unbounded are
  bundled in the binary, so no font package needs installing and Studio no
  longer warns about missing Inter, Alexandria, Cairo or Amiri fonts.
- **Eighteen languages, all left to right.** Arabic, Persian and Urdu are
  removed in this fork: their catalogs, language choices and the Arabic font
  sync to your desktop are gone, and right-to-left text you actually read
  (a song title, a note) still lays out correctly. Existing configs that
  asked for one of those languages open in English instead; everything else
  in your config is untouched.
- **The shell's plugins wear Material 3 Expressive.** Bar items and panels
  across the shell - Brightness, Pomodoro, Clock, Media, Notifications,
  Screenshot, Audio, Network, Power, Resources, Weather, Clipboard, Tray,
  Quick settings, Updates, To-do, Notes, Process hunter, Drives, Containers,
  Services, Backups, Feeds, Reddit, Stash, Home Assistant, Phone Connect,
  Translator, Mini stats, World clock, Network speed, Privacy,
  App permissions, Wallpaper, Main menu, Workspaces, Dock and the cursor,
  icon, boot and sound theme pickers - now lead with one clear hero, group
  their content into calm tonal cards without divider lines, seat their
  icons, use connected pill groups and name every state in words as well as
  colour. Every setting, action and shortcut is kept.
- **Panel heroes and tiles lose their gradient sheen.** The headers,
  heroes, icon seats, avatars and progress fills that still blended two
  colours now sit on one flat tonal fill, so every panel reads as the
  same Material 3 Expressive surface. Studio's heroes, previews and
  cards, the OSD pill and its level bar follow the same rule. Nothing
  about what they show changes.
- **The bar and dock now-playing items are one compact pill.** Round album
  art and previous, play / pause and next transport sit on a single plain
  pill in the bar and at the dock's end, with a smooth wave of the live
  spectrum in the theme accent along its bottom. The opened player is
  plain too: square art, the track's time, a big flat play seat, and
  Material 3's wavy progress line as its seek bar. The bar item has
  its own settings in Studio — its title, how long it stretches, and how
  calmly its wave follows the music.
- **The world clock is a calm list on a tonal card.** Its cities sit under
  a World clock header with a round + button that opens its settings in
  Studio, where you add, remove and reorder the cities and choose how
  many show (up to eight at once).
- **Your processor, memory, graphics and temperature as their own cards.**
  Place the CPU load, RAM load, GPU load and temperature separately on
  the desktop, each a rounded card with its value big, its recent
  history under it, a second reading in its top corner (the temperature
  on the CPU card, memory used of total on the RAM card) and the other
  readings in its foot. The old three-tile row is still there if you
  pick several measures for one widget in Studio, and a card with no
  reading, like a battery on a desktop, is left out.
- **The Resources panel now wears the desktop stats cards' look.** Its
  CPU load and RAM load cards lead with the same scalloped pastel
  badges, pastel corner pills and smooth history lines as the cards on
  your desktop, on calm tonal surfaces instead of the old saturated
  hero and bar charts. Graphics, storage and top apps follow the same
  language. The temperature section is gone: the CPU and GPU
  temperatures already ride in their cards' pills, and the panel is
  shorter for it, ending at top apps. The full sensor list is still
  in the `system resources` command.
- **Fetch turns your system into a poster.** A new window shows your
  name as one giant mixed-weight word, your CPU, memory and graphics
  figures as huge numerals, the temperature and battery on a bold
  colour strip, and the classic system lines underneath — type and
  shape instead of charts, in your theme's colours. It is a real
  window, so you can capture it cleanly and share it; its bar icon or
  `mandara msg fetch open` opens it, **Copy text** gives you the same
  summary as text, and closing it ends it.
- **The Process hunter wears the same cards.** Its CPU and memory
  summary is now two cards with scalloped pastel badges, big figures
  and smooth history lines, its header badge matches, and the Group
  toggle and CPU/Memory/Name sort light up as pastel pills when
  chosen. Searching, grouping, sorting and ending processes work
  exactly as before. And no badge is the same shape twice over: the
  headers are arches, CPU a four-sided cookie, memory a square,
  graphics a diagonal pill, the temperature a sunny wave and the
  battery a bun — the same shapes on the desktop cards and in both
  panels, each traced from the official shape chart and glyph-fitted,
  instead of one cookie everywhere.
- **The classic clock is two rows of giant interlocked digits.** The
  hours sit over the minutes with no colon between them, neighbours
  tucked a little into each other and the two rows overlapping, each
  digit taking one of two tones in a checkerboard. Nothing sits behind
  the digits but a soft shadow, and the small seconds or AM/PM at the
  top corner still shows when you ask for it.
- **The headline clock is stacked digits now.** Its hours sit over its
  minutes as huge woven bare digits, in two tones with no colon and
  no date. The small mark at the top corner is the live seconds when
  you ask for them, or AM/PM on a 12-hour clock.
- **The pill, ring and shape clocks are tonal heroes now.** The minimal
  clock sits on its stadium plate at last, huge time over a quiet
  percent line. The ring clock is a filled disc with a thick wavy
  progress line round its time, and its date can be turned off. Time
  in a shape stays in one shape and shrinks its time to fit inside it,
  so the turn-every-minute setting is gone.
- **The dot-matrix and digit-box clocks are calmer now.** The square pixel
  clock is gone, and a clock saved with it shows the dot-matrix clock
  instead. The dot clock's round dots now sit on its tonal plate, and the
  digit boxes are connected tiles with no rim line and no week strip under
  them, just the AM/PM chips. The Square dots, Unlit dots, Box shape and
  Week strip settings went with the old looks.
- **The orbit clock is gone, and the slanted HUD and numerals clocks
  are calmer.** The orbit clock's rings buried the time in decoration,
  so a clock that was one now shows as the analog dial. The slanted
  HUD clock lost its hard offset shadow for a soft one, and the
  hands-over-numerals clock shows its giant numerals stronger, with
  two-tone hands like the dial's.
- **Your to-dos and notes have a desktop card.** One dark card carries
  your to-do list and your recent notes behind two tabs: tick a task or
  delete it where it sits, click a note to open it, and use the card's
  + to add in its panel. You pick which list it shows and how many rows.
- **The record player is a player card now.** The desktop music widget
  that sat on a turning record is one wide card: the cover fills one
  side to a straight seam, and the track, its buttons and a small arrow
  to the media panel sit on the other. It no longer turns or shows a
  progress line, so its Turns and Grooves settings are gone.
- **Studio's settings wear Material 3 Expressive.** Pages open with a tonal
  glyph seat and a large Unbounded title, settings groups are soft tonal
  cards without divider lines, and switches, filter chips, buttons, tabs and
  the search field take their expressive shapes. Studio reads in **Google
  Sans Flex** by default (both fonts ship with Mandara, so nothing has to be
  installed). Your own font choices still win.
- **Desktop widget settings open as one sheet.** In Studio → Desktop →
  Widgets, choosing a widget opens its own animated page with a live
  picture of it and Place, Look, Shape and Content faces one at a time.
  Back or Esc returns to the list where you left it, and the arrows step
  straight to the next widget, instead of a long editor pushing the rest
  of the page down. A clock's Shape face shapes its dial, colour and
  accent choices reach the dial, and settings a widget cannot use, like a
  plate behind a dial, are no longer offered.
- **The rest of Studio's settings join the Material 3 Expressive redesign.**
  Displays, Audio & Media, Network & Bluetooth, Power & Idle, Input, Keyboard
  Shortcuts, Date, Time & Location and Applications now lead with a tonal hero
  built from real data, group their settings into calm tonal sections, and keep
  their existing behaviour. Page titles now sit clear of the window edge
  instead of against it, and Applications' tabs are a connected segmented
  group.
- **Extend gets the same Material 3 Expressive treatment.** The plugin store
  (Discover's featured hero and shelves, Installed, Updates, Community and
  the Develop handbook), the plugin product pages and settings modals, the
  Compositor control center and the AI Shell Agent now open with tonal heroes
  built from real data, group their content into calm tonal sections without
  divider lines, and use connected segmented controls - with every existing
  setting, action and shortcut kept.
- **The Mandara pages complete the Material 3 Expressive redesign.**
  General's language cards are a proper selection grid and its keyrings card a
  grouped list; Profiles & Backups reads as a timeline with a designed
  composer for saving and moving settings; Performance's live CPU, memory and
  frame-time charts are drawn as expressive micro-charts; Maintenance leads
  with a health hero and shows each check, download and backup as a status
  row; and About is a full product page whose update card changes with the
  real update state. Every existing setting, action and shortcut is kept.
- **Users is a hub for the people on this computer.** The page leads with
  your own account (avatar, role, e-mail, last sign-in and quick actions),
  counts people, administrators, locked and system accounts at a glance,
  and only raises account care when something is actually worth knowing
  (automatic sign-in, an account without a password, locked accounts). Every
  account is a card with you first, an **Add someone** tile ends the grid,
  and loading, empty and unavailable states are designed instead of blank.
- **Privacy explains itself.** A hero shows each device's indicator state
  and how many apps it never reports, the indicator switches say why they
  are locked instead of disappearing, each device gets its own ignore list
  with removable entries, and a short explainer is honest about what
  Mandara can see: that a device is in use, never its content.
- **The login designer is easier to work in.** The live preview and its
  actions share one tonal card, each tab shows a dot when that part differs
  from the defaults, and a line above them counts the changes ("3 changes
  from the defaults · Draft saved automatically") with a Reset all. Settings
  that depend on another one stay on screen, dimmed with the reason they
  can't apply yet, instead of vanishing. The Lock tab opens with a large
  preview of the chosen design, its name and a Preview button.
- **A bar item for your OpenCode Go plan.** The new OpenCode Go plugin shows
  how much of the 5-hour, weekly or monthly limit you have spent — one
  percentage in the bar, amber at three quarters and coral when the plan is
  spent — and its panel breaks all three meters down with reset countdowns
  and the headroom each leaves per day. The key is saved in your desktop
  keyring and only ever sent to opencode.ai; the plugin checks once every
  half hour, sooner only while a limit is about to bite, and never while
  nothing of it is on screen. Switched off by default.
- **Two bar items can now stand down when they have nothing to say.** Studio
  → Plugins gains _Hide when empty_ for Notifications (no bell while nothing
  is kept; the moon of Do not disturb keeps it) and _Hide when charged_ for
  Power (no battery while it is plugged in and idle — full or held at a
  charge limit — so only a battery that is doing something shows). Both are
  off by default.
- **The tray is one arrow that opens its box, like other desktops.** Studio →
  Plugins → System tray → _App icons in the bar_ is off by default now: the
  bar keeps a single chevron in place of the app icons, pointing the way the
  panel drops out, and clicking it opens the tray panel with every app —
  icons, titles, chevrons into each app's menu, and the coral dot when one
  wants attention; a back row above an app leads to the list again without
  closing the panel. Turn it back on to keep an icon per running app in the bar
  (idle ones only with _Show idle items_); minimized Stash shelves keep their
  cell either way.

- **A Brightness plugin for the bar, with one slider per display.** Its panel
  lists this machine's own panel and every external monitor that answers
  DDC/CI, each with its own slider and percentage: dim the laptop panel
  without touching the desk monitor, or set each one exactly. The bar icon
  shows the level (switch it off in its settings) and scrolls to dim
  everything, and the brightness keys, the OSD and the panel always agree.
  External monitors are read again only while the panel is open, so nothing
  runs in the background; when DDC/CI can't be reached the panel says why
  (the `i2c-dev` module, the `i2c` group). `mandara msg brightness displays`
  and `brightness display <display> <percent>` script it.

- **Tab finishes a command in the launcher, arguments included.** Type
  `display bri` and Tab gives you `display brightness `, then the connected
  outputs, then a percentage — the shell's own values, an argument's choices,
  on / off, theme and plugin ids, languages, or what the command's examples
  show, for every command the catalog documents. Where there is nothing to
  finish, Tab still moves the selection.

- **A right-click on a bar item opens its settings, where you are.** In Studio
  → Bars, a click on a bar item or a pool cell still opens the move / remove
  menu (now with _Settings_ beside _Details_), and a right-click opens that
  plugin's settings as a popup over the page on screen, so a plugin is
  changed without going to Plugins first.
- **The Translator translates as you type, and Enter pastes it.** The Paste
  and Translate buttons are gone: a pause in typing (600 ms by default,
  `translator.auto_delay_ms` in Studio) sends the text, and **Enter** pastes
  the translation into the window you came from and closes the panel.
  **Shift+Enter** is a new line.
- **The Clipboard panel opens on its search box, and Enter pastes.** Typing
  filters at once, **↑/↓** select a row and **Enter** pastes it into the window
  you came from before closing the panel (a click still copies, or pastes,
  according to `clipboard.click_action`). The query clears after a paste, so
  the next open shows the whole history.

- **The Compositor page shows only the desktops you have.** It offers a tab
  per compositor installed on the machine (plus the one running), and with a
  single desktop the tab row goes away entirely, so Umbriel-only machines no
  longer see MangoWM, Niri or any other compositor's settings. The window-rule
  builder follows the same list: it lists the options the shown compositor can
  carry out, and its support dots only mark compositors that are installed.
- **Umbriel's own settings, and your theme's whole colour scheme.** A new
  Umbriel group covers what the compositor documents and Mandara left out:
  outer ring width, drag opacity, opaque fullscreen, window decorations, blur
  radius / passes / noise / brightness / contrast / saturation and optimized
  blur, shadow softness and offsets, and the blur behind Mandara's own bar,
  panels, dock and notifications (popups too, with an alpha threshold so a
  see-through bar or dock still shows it, and a live-blur switch that blurs
  the windows behind panels rather than the cached wallpaper). _Sync colors
  with the compositor_ now writes the palette's `[colors]`,
  `[colors.border]`, `[colors.overview]`, `[colors.tab_bar]` and
  `[colors.title_bar]` tables, so the compositor's panels, borders, overview,
  tabs and title bars follow the theme along with Mandara's.

- **The window-rule builder matches what your compositor matches.** Rules can
  now select on the layout and the output (regular expressions), and on
  Umbriel also on scratchpad windows, dialogs and windows maximized to edges,
  and set a per-rule `default_maximize`, `border_width` and `corner_radius`.
  Every match is checked as a regular expression, and a rule that matches
  nothing says so.
- **Umbriel's appearance, blur and shadow options live where they belong.**
  They sit in the Window look and Effects cards with the rest of their kind
  (outer ring width and drag opacity beside the gaps and border width, blur
  and shadow detail beside the blur and shadow switches) instead of a card of
  their own, and they only show under Umbriel's tab.
- **The Add a widget gallery wears Material 3 Expressive.** Widget tiles are
  tonal cards that tighten their corners when pressed, group headers carry a
  count, and a clear banner says when the widget list is full.
- **Fewer, clearer widget choices.** Look-alike widgets now share one tile in
  Studio's Add a widget gallery: Headline joins Digital, Greeting and Day
  numeral join the new Day family, and Thermals joins System monitor. Each
  family's **Style** row still offers every design.
- **Desktop clocks read as Material 3 Expressive cards.** Each clock sits in a
  tonal shape (a card, or a dial for round faces), the time is the emphasized
  hero with an accent rule under it, and the date is a tracked supporting
  label.
- **The analog clock is a Material 3 Expressive dial card.** Its dial is a
  scalloped tonal shape with dot hour marks, its hands are capsules round a
  pinned centre with the minute hand in the accent colour, and the date and
  weather sit in pills under it. Studio gains a two-tone hands switch and a
  date-and-weather pill style.
- **The countdown is one widget made of tiles.** Minutes left today sit in a
  scalloped badge beside rounded cards counting the days to the weekend,
  to next month and to next year, each in its own tone from your theme.
  Show one tile, two side by side, or all four in a grid, and pick which
  measures it shows in Studio; your own date can be a tile too. A countdown
  placed before this change keeps counting to its date.
- **The minimal clock is a simple pill.** The date sits over a huge time in
  a stadium-shaped tonal pill, and how much of the hour or day has passed
  sits under it as a percent. Studio gains a switch for that percent line
  and a choice of the hour or the day, and every widget's plate can now be
  a stadium too.
- **The weather widget is a Material 3 Expressive card.** The large
  temperature and its sky icon sit in a pale pane beside a dark one
  holding the place, the condition, and the humidity and wind. Every
  other weather layout stays as it was.
- **The week strip is a card.** This week sits on a large rounded card
  under an accent pill with the month and year, and today is marked on
  a small accent tile. The marker shape and event dots still work as
  before, and every other calendar stays as it was.
- **The Weather panel is a poster.** The panel now opens on the
  animated sky in Fetch's poster language: the temperature as one
  giant figure with the condition in a pill beside it, the place and
  the time it was checked in the header,
  and feels-like, humidity, the next sunrise or sunset and today's
  high and low in the line under it. Below, one primary strip shows
  the wettest hour coming and the wind, the next hours follow as
  columns, and the five days ahead are pill rows with their ranges. A
  Refresh button in the footer fetches the forecast on demand. The
  bar chip, the sidebar card and every setting and command work as
  before.
- **The sidebar cards are posters too.** Quick settings opens with the
  Wi-Fi network in its header; on toggles are filled tiles with a check, off tiles
  carry no state word, and brightness is one bright strip with its
  percentage stated once. The Weather card now headers its sky with
  the place and check time, puts the condition in a pill beside the
  temperature and the day's high and low at the right of its line, and
  the Sound card is the panel's output hero in miniature: the device
  and its level on a bright strip with the slider inside, the
  microphone and playing apps under it. Every toggle, slider, picker,
  command and setting works as before.
- **Hide private details in a screenshot.** The snipping toolbar gains
  Pixelate and Blur tools (P and H): drag a box over anything sensitive and
  the overlay previews the real effect, which is baked into the copied and
  saved image.
- **Round the letters.** A Roundness slider in Studio → Themes rounds the
  letters of variable fonts such as Google Sans Flex across the whole shell,
  from sharp at 0 to fully rounded at 100.
- **Looks fit on one screen.** The Themes → Looks gallery shows two rows, with
  the look in use first, and a Show more chip brings the rest back (Show fewer
  folds them again) with the same spring morph as a fold. The compact list
  still shows every look.
- **Wallpaper colors fill their card.** In Themes → Colors & style, Colors from
  your wallpaper now sets the wallpaper beside its lead colors as a media chip
  and draws every Material You style across the full card width, with a check
  on the style in use, instead of a thumbnail column that left half the card
  empty.
- **Plugin icons are Dux tiles.** Every built-in plugin's icon now sits on the
  same Dux squircle, painted from that plugin's own accent colour with the
  shared rim and sheen, so the Studio store, plugin cards and marketplace
  covers read as one family. Each plugin keeps its glyph.

### Fixed

- **Upstream bug fixes across apps, panels and the lock screen.** Desktop entries decode escaped text and `$TERMINAL` options, launcher conflict checks recognize Sway `exec` chains and environment assignments, Bluetooth and Network search once when a panel opens, a pinned panel stays in screenshots, empty password fields keep their hint still, PAM rejects NUL answers, and app-theme exports delay the desktop colour-scheme announcement only briefly.
- **More upstream fixes.** Vendored zbus 5.19 carries the RUSTSEC-2026-0724 fix so a message with an unknown D-Bus header field or flag no longer stalls the connection; blurred shadows use a closed-form approximation instead of four shader samples; Updates shows when marketplace plugins were last checked instead of pretending an unchecked store is current, and failed update checks ask again instead of serving the old answer.
- **Upstream fixes.** Smaller marketplace and archive limits close symlink, PAX-size, SVG-image, plugin-memory and downloaded-picture holes; plugins keep their permissions, settings and stored data to the publisher they came from; sandbox installs cannot write outside their folder. Browser and Studio ask GitHub only when needed, with a saved plugin list and backoff after failed update checks. Clipboard history debounces restores to avoid overwriting a new copy, video wallpapers hold far less memory while decoding, spring motion settles once it is out of sight, foot gets current colour sections, and NVIDIA monitors find their DDC/CI bus by EDID. The lock screen closes its grace period on sleep or an explicit lock, survives shell restarts and keeps explicit locks across unlock claims; long login messages wrap on the card, sidebar tabs stay reachable at narrow widths, and launcher late replies are summarized like immediate ones.
- **Startup after plugin switches run early.** The plugin lifecycle sync no longer asks for the hub before it is installed, so On-screen displays and Automations do not crash startup while their services start up.
- Fixed weather wind units on the desktop widget and condition lookup across languages, readable repeat counts in dark mode, disk figures beside long names, text clamping and line-wrapper panics while fonts change, streamed image/lighting, video and wallpaper decoding fixes, display profile/undo handling, and several test-suite and build fixes across services, doctor, and Studio.
- The lock screen, panels, launcher, desktop widgets and Studio received the upstream text and layout fixes, including ellipses on clamped text, keeping a text whole when it fits, and keybind descriptions for Jay and Pinnacle.
- **Translator takes the keyboard when it opens.** Opening the translator panel now puts focus straight in its text box, even when the panel surface or the launcher held focus before, and the box takes it back when the language picker closes without stealing it while you type.
- **Notification popups have one background.** A free popup no longer paints the bar's frame colour behind its card, which showed as a second, paler edge around the corners; its clip and shadow now follow the card's own radius.
- **Fetch opens from the launcher.** The Fetch entry in the launcher now opens the poster window; it used to ask for a panel Fetch does not have, so clicking it did nothing.
- **The screenshot toolbar steps aside while you select over it.** While a drag's selection covers the toolbar, it hides so the area you're choosing stays visible, and it comes back when you let go.
- **Picking a colour works with a panel open.** The eyedropper closes the panel at once (as the screenshot tool does) instead of waiting a fixed moment on its closing animation, so neither the frozen frame nor the picker sits under a panel that is still there.
- **The dock menu matches the other context menus.** Its rows are grouped into the same tonal cards as the desktop menu, on the same glass surface instead of a flat fill.
- **The poster launcher groups its results.** Each section on it (apps, actions, commands…) is one grouped card with its heading above and its rows nearly flush inside; the selected row keeps its accent fill, and the flat list keeps its separated pills.
- **VPNs are grouped.** The saved VPNs in the Network panel sit in one grouped card, the connected one still filled in the accent, and each row keeps its own hover.
- **OpenCode Go is grouped.** The Sessions and Plan rows on its panel now sit inside one grouped card each, and the session rows are taller: three fit before the list scrolls, so the common case reads without scrolling.
- **The wavy meters move.** The CPU, memory, disk and GPU level meters in the Process hunter and Resources panels now travel like the rest of the Material expressions instead of standing still (they still hold under reduce motion).
- **The brightness hero matches the sound card.** It now wears the accent like every other hero (primary with on-primary ink) on the shared card surface, instead of a flat, opaque fill mixed from the surface colour.
- **Brightness comes back.** Each screen's brightness is remembered, and put
  back when the shell restarts, after a reboot or on waking from sleep, for
  the laptop panel and DDC/CI monitors alike, retrying while a monitor's
  DDC/CI comes up so an external screen no longer stays at its reset level.
  _Remember brightness_ in Studio → Displays turns it off.
- **Tab finishes more command lines.** In the launcher, `record screen` now
  completes the connected displays (as `display brightness` already did),
  `record start` completes screen, region and window, and `record mic`
  completes on, off and toggle. A command's example values are also only
  offered for the exact command line they were written for, so another
  subcommand's words no longer leak in.
- **The OSD preview is the real OSD.** Studio → On-Screen Displays draws the
  shell's own card (the wave meter, the shape seat, the mono eyebrow and the
  figure) at your size, opacity and value settings, instead of an older flat
  imitation that had drifted from it.
- **AppImage apps get their Dux icon.** When a desktop entry's icon is a file
  path (an AppImage's, often inside a mount that is gone), the shell now looks
  the app up in the icon theme by its desktop id first, so the generated icon
  is used instead of the raw file.
- **Mouse and Touchpad stack, and the mouse folds away.** Studio → Input now
  puts the two cards in one full-width column instead of squeezing them side
  by side, and the Mouse card collapses to its header when no mouse is
  attached (it says so, and one click unfolds it).
- **Device highlights stay inside their card.** In Studio → Audio & media,
  the current output or input device's tinted row is now inset and rounded,
  so the card's corner no longer cuts it.
- **A lost app theme backup no longer warns forever.** When the saved copy of
  one of your app theme files is gone, Mandara now takes back the theme file it
  wrote (or keeps the one you edited) and stops retrying it on every theme sync.
- **The launcher strip's icon leads its word.** In the Poster look, the
  selected result's icon now sits at the start of the big word's own row,
  instead of as a small badge in the far corner — icon, name and arrow
  read as one line. The kind keeps its label at the top right.
- **Clear all sits at the top of the notification center.** It moved out
  of the footer into the header, as a labeled pill in the urgent tint, so
  the one command that empties the list reads clearly before you scroll.
  The sidebar tab's clear icon takes the same coral ink. Do not disturb
  stays pinned in the footer.
- **OpenCode Go no longer shows its spotlight session twice.** The session
  on the big strip no longer repeats as the first pill directly under it;
  the strip opens the same detail, so the list below it carries every
  other session only.
- **On-screen display percentages match their numbers.** The percent sign
  now takes the figure's own size and sits on its baseline, instead of a
  smaller raised run beside it, in both the horizontal and vertical pills.
- **Your own Looks with a wallpaper palette apply again.** A saved look
  that unset the theme source's variant or seed made its whole set of
  changes fail to apply (and the look disappeared from the gallery):
  applying it now keeps every other setting it changed.
- **Panels close when you move to another monitor.** Moving the pointer to
  another screen, or clicking a window there, now closes a panel opened on
  this one instead of leaving it open with the keyboard, so typing in the
  other screen's window works straight away. A pinned panel still stays
  open, and coming back within the **Close delay** (`panels.leave_delay_ms`)
  keeps the panel as before.
- **Player and stats desktop widgets no longer vanish when they have
  nothing to show.** With no player loaded, every player face — the
  player card, pocket player, shaped cover, side pill and lyrics —
  stays in place at its usual size around a Nothing playing
  placeholder instead of disappearing from the desktop. A System stats
  widget whose picked readings this machine cannot provide (a battery
  tile on a desktop with no battery) shows its empty state too, like
  the other widgets. Neither placeholder ticks or repaints while idle.
- **No corner flares without a screen frame.** The edge bar's concave
  corner curves hung below the strip at the screen's sides even with the
  screen frame off: a little drip into the wallpaper at each end, gone only
  by setting the flare radius to zero, which also squared off every panel.
  Without a frame the bar now ends square at the edge, a joined side rail
  meets it and the far edge square too, panels and the flush sidebar keep
  their flares, and with a frame on the corners still curve into its
  strips.
- **Night light recovers after sleep on its own.** Waking the laptop could
  leave the screens warm or cold with the gamma control Mandara was using
  gone (the compositor drops or refuses it across sleep while the output
  reconfigures), and turning night light off or on again did nothing until
  an on→off cycle. Night light now re-sends its target on wake, retries a
  refused control with backoff until the output accepts it, retries controls
  the compositor took away when an output is reconfigured, and sends an
  identity ramp before releasing a control when turning off — so the
  schedule and the first off work without a manual toggle.
- **The log no longer fills with "can't render at a zero size".** An icon
  caught at zero size for a frame or two (while its panel or pill was still
  opening, for example) was logged as an error each time, sometimes several
  times at once. A zero-size icon now simply draws nothing that frame, the
  way a zero-size image already did.
- **The log no longer repeats a decorations line for every surface.** On
  compositors without a server-decoration protocol (Umbriel among them),
  Mandara logged "falling back to client-side decorations" every time it
  created a window, including its layer surfaces, which never have
  decorations to negotiate. Windows now follow the compositor silently
  (the fallback is logged once), and Studio still lets a compositor that
  offers decorations draw its own frame.
- **A symlinked system GTK theme exports cleanly again.** When
  `~/.config/gtk-4.0/gtk.css` is a symlink to a root-owned theme file, as
  adw-gtk3's installer leaves it, exporting app themes used to fail with
  "Permission denied" while trying to edit that system file. Mandara now
  imports the theme file from its own `gtk.css` instead, leaving the
  system file untouched, and switching GTK theming off restores the
  symlink exactly as it was.
- **Dock icons sit directly on the glass again.** Every dock icon drew a
  faint tonal plate behind it, which showed as a dark translucent square
  behind icons with transparent corners. The plate is gone: icons stand
  on their own on the dock's glass, as the dock guide describes.
- **Round desktop clocks are their proper size again.** The Hands over
  numerals, Ring and Orbit clocks drew a round plate sized to their corner
  to corner diagonal, so they loomed far bigger on the desktop than in
  Studio's gallery. They now sit in the same card shape as the other
  clocks, at the size the face itself was drawn at.
- **A notification no longer restarts the shell.** Showing a toast — the one a
  finished screenshot posts, for example — could panic the shell and bring it
  back a moment later; notifications now render without that stall, so taking
  a screenshot keeps the session as it was.
- **The ring menu's curves no longer look like pixel art.** Its glass disc,
  item buttons, pearls and the highlight strip along the edge now fade out
  over a few pixels instead of ending on a one-pixel staircase, and the
  specular rim is softened with them, so the ring reads as a smooth circle
  on a 1x display.
- **A recording you started from the launcher shows itself, and can be
  stopped there.** With no Screenshot chip in the bar nothing said a
  recording was running, and stopping it meant going back to the launcher.
  Studio → Plugins → Screenshot → _Recording indicator_ now offers a small
  floating pill on the display being recorded (red dot, elapsed time, pause
  and stop, inside the screen's frame and clear of the bar), the Screenshot
  chip coming out in the bar until the recording ends, or nothing at all;
  the pill is the default. The pill stays out of the way only when the
  chip is already on that display's own bar (a side bar's column doesn't
  count), and it opens on the display being recorded, whatever has the
  focus.
- **A panel on a monitor without a bar floats free instead of hanging from
  nothing.** Where the bar is left off a display (`[displays.surfaces.bar]`),
  its panels used to keep the attached shape: a square top pinned to the top
  edge, as if the bar were there. They now float a frame gap inside the
  screen's edges and are rounded on every side, the same radius as their
  bottom corners, following _Roundness_ like the rest of the shell.
- **A click in the Clipboard pastes into the window you came from.** With
  `clipboard.click_action` set to **Paste**, clicking a row put the entry on
  the clipboard but the Ctrl+V landed on the panel's own surface, which keeps
  the keyboard while it is mapped, so nothing appeared. Clicking now hands
  the keyboard back to that window first, exactly as Enter already did.
- **Switches and buttons answer a click instead of outlining it.** In
  Templates, a focused switch drew a square ring around its pill, and every
  button kept a box after a click: the ring now follows each control's own
  rounding and shows only for keyboard focus. Switching a template on also
  reads as in progress at once — its switch turns on and the button says
  **Applying…** — and a template you installed before is switched on from
  its files here, without downloading it again. A long template name shortens
  with an ellipsis instead of breaking mid-word.
- **A selected card's edge follows the card's own corners.** The accent ring
  around an enabled template was a plain border over the rounded fill, so the
  fill poked out past it in a pale crescent at every corner, and on a cut or
  squircle card the ring traced a smaller rounded rectangle inside the shape.
  Cards now paint their edge along the shape they draw, so the fill and its
  ring share one outline.
- **Umbriel accepts Mandara's file again.** Its `focus.follows_mouse` became
  an enum (`off`, `sloppy`, `always`) and Mandara still wrote a boolean, so
  Umbriel rejected the whole drop-in and the shell's writes rolled back. The
  switch now writes `off` or `sloppy` (`always` stays yours to set in
  `config.toml`).
- **Panels opened from the launcher start typing at once.** The bar's surface
  only took the keyboard on a click, so a panel opened from the launcher or a
  command left it with the window behind — typing went to the terminal. A panel
  now holds the keyboard while it is open (a pinned one keeps only the
  on-demand focus a click gives it).
- **Screenshots no longer close your panels.** A screenshot taken from a
  keybind or a command closed whatever panel was open before capturing, so a
  translator or clipboard panel could never be in the frame. Only the
  screenshot tool's own panel still goes first, so its buttons are not in the
  capture.
- **The caret sits past the spaces you type.** In any text field, a space at
  the end of the text sent the caret to the start of the line, and a run of
  spaces left it at the end of the last word instead of after them: the shaper
  trims trailing whitespace, so its width was lost. The hint of a focused empty
  field also stays visible now.

### Improved

- **Less work while idle and opening panels.** The plugin store is read in one request and searched locally, weather scenes share one 30 fps redraw beat, and the lock screen paints straight into its shm buffer instead of a scratch copy.
- **The shell and Studio hold less memory after you use them.** Text now loads only the font faces a request matches, CJK punctuation uses the CJK fallback instead of scanning every installed font, plugin configs and pictures are shared weakly or dropped when their view closes, window previews and app rows are shared between frames, notification icons decode at their drawn size, Studio's Compositor and Config doctor pages let go of their reports and lists when left or hidden, and Studio uses the same tuned allocator upkeep as the shell. Measurements on a given machine still include file-backed code and GPU driver pages in native RSS, so compare anonymous memory and a fresh session (`cargo xtask resource-check`) rather than only the Studio card.
- **Wallpaper colors are remembered per wallpaper.** Studio → Themes remembers the lead color and scheme style you choose for a wallpaper and brings both back when that wallpaper returns, including after turning Match colors off and on. Turn **Remember colors per wallpaper** off in Studio → Wallpaper to use one shared fallback instead; up to 256 wallpapers are remembered.
- **Wallpaper colors sit right under the theme preview.** Studio → Themes → Colors & style now puts _Colors from your wallpaper_ directly below the live preview, above _Looks_, so the palette generated from your wallpaper is the first thing after the preview.
- **The recording pill can live in any corner.** Drag the floating recording pill to a corner of its display and it snaps to the nearest one, stays inside the usable area clear of the bar, and remembers that corner for the next recording. While dragged it follows the pointer and only snaps after you let go. Studio → Plugins → Screenshot → _Pill corner_ sets it too, and pause and stop still work as before.
- **Fetch's poster moves.** The theme palette's dots are Material 3 Expressive shapes now, each running the library's loading transform a step after its neighbour, and the live figures count up to every new sample instead of jumping straight to it.
- **Menus grow out of where you click.** The desktop context menu now blooms
  from the click point instead of fading in place, and its rows arrive one
  after another.
- **Motion follows Material 3 Expressive.** A new *Motion scheme* setting
  (Studio → Motion) picks Expressive, whose springs may overshoot, or
  Standard, which stays calm with no visible bounce; colour and fades are the
  same in both. Panels, menus, dialogs, the OSD, notifications and Studio now
  move on Material's own springs.
- **Every Material widget follows your motion scheme.** The gpui-m3 controls
  (buttons, chips, menus, sheets, sliders) now switch between Expressive and
  Standard with the rest of the shell instead of always bouncing.
- **Lists cascade in.** Rows, tiles and cards enter with Material's 40 ms
  stagger by default, capped at six; set Cascade to 0 to bring them in all at
  once.
- **Material progress and bar shapes come from the Material 3 library.**
  Every meter and progress ring is Material 3 Expressive now, drawn by
  gpui-m3 in Mandara's own colours and typeface, and the Progress design
  setting is gone; the bar's round icon shapes come from the same library.
- **Every wavy meter's wave travels now.** A meter's wave keeps moving
  toward the reading start while it shows, everywhere meters are drawn,
  instead of some lines sitting still next to flowing ones (reduced
  motion still holds every wave still). Thin meters are 6 px tall now,
  so their waves stay visible and moving on long fills.
- **Updated to upstream Mandara 0.61.0**, keeping this fork's own
  designs, plugin set and configuration: the compositor, theme, media and
  translation improvements of the release are in, and the skwir file
  manager and the companion binaries are not.
- **Studio's Desktop → Widgets page opens without the hitch.** The widget
  previews and gallery pictures are now painted in the background instead of
  all at once while the page opens, so the page appears straight away and
  the pictures fill in a moment later. App template catalogs also load
  their sources side by side instead of one after another.
- **The clock panel's header follows the day you picked.** It no longer
  repeats the time at hero size across its own rows: the tile, weekday,
  week and day-of-year now sit in one compact row beside a smaller ticking
  clock, and picking a day updates all of them (with how far away it is),
  so the calendar below gets the space.
- **Window rules read as labelled lines.** Each rule is a fold: closed it shows
  its app and one line of what it does, open it shows the app id and title,
  then a **Match** list (layout, output, scratchpad windows, dialogs,
  maximized to edges) and a **Settings** list (floating, global, maximized,
  opacities, border width, corner radius), each value right-aligned with the
  option's help under its name. Tri-state options are one segmented control
  everywhere (Any / On / Off, Any / Yes / No), the little compositor-initial
  dots on every option are gone, and **Add rule** and **Pick running window**
  sit above the list, so a rule you add opens and scrolls into view.
- **Less work in every frame.** The spring solver advances all of a value's
  channels from one exact solution instead of re-solving the oscillator for
  each, liquid bar indicators stop testing capsules that cannot affect the
  shape, colour conversion no longer converts each token twice (and maps the
  gamut in the space it is defined in), a scene sorts only the primitive lists
  that are out of order, and icons reuse their asset paths instead of
  rebuilding them for every element. The pixels are the same; there is less
  CPU behind them.
- **Window animations reach Umbriel.** The Motion page's window style and
  speed now write Umbriel's `[animation.windows_in/out]`, move, resize and
  workspace tables into Mandara's drop-in, checked by `umbriel config
  validate`. Your own `animation.toml` keeps every key Mandara doesn't set,
  and *Your compositor's own* still writes nothing.
- **The Process hunter's rows use their full width.** The End button now
  floats over the end of a row while you hover it instead of reserving a
  blank column beside the memory figures, so process names and command
  lines show more before running out of room.

### Changed

- **Mandara now uses your desktop's fonts beyond its own two.** Google
  Sans Flex and Unbounded are the only text faces bundled: code uses your
  desktop's monospace, and every other script (Arabic, CJK, Devanagari,
  Bengali, Telugu) uses the fonts fontconfig already picks for it. The
  Maintenance font downloads (CaskaydiaCove, JetBrains Mono, Bangers) are
  gone, and Looks that named those faces use the bundled ones instead.

- **Some desktop widgets are gone.** The system monitor, decorations,
  visualizers, fun and productivity desktop widgets, and the stacked,
  progress, day and text clock families, have been removed. Widgets you had
  placed are replaced with the nearest kept widget, and Looks that used the
  removed ones have been remapped to kept widgets.

- **Themes is down to what changes your look.** The Studio and Components
  tabs are gone: Material Expressive is the only design. The Ink controls
  are gone with them, look cards are tonal Material cards instead of
  bordered ones, and the theme and look previews use flat tonal skies
  instead of gradients. The page header no longer repeats the sidebar
  group's name above the title.

- **Wallpaper is Material through every tab.** The current-wallpaper card, the
  slideshow card and the generator's hero are flat tonal cards instead of
  gradient washes, with the same rounded corners as the rest of Studio, and
  the desktop card's quick actions sit on a tonal strip instead of under a
  divider. Folder tiles mark the wallpaper you have with a tonal fill (the
  keyboard focus keeps the ring), the search field sits on the higher
  container tone, and style and palette tiles fill with the primary container
  when chosen instead of drawing a border. The wallpaper transition is a
  compact cloud of effect chips, with the chosen effect's description under
  it, instead of eleven full-width sentences.

- **Bars opens on an index, not a wall of plugins.** The plugin pool under the
  bar's zones now shows one compact row per category, with a peek at what each
  holds and how many; picking a row or a filter chip lists that category's
  widgets. The card is a Material tonal surface with an expressive search pill
  and filter chips, and the widget cells, placed badges and category rows use
  tonal fills and grouped corners instead of borders, so finding a widget is
  a few rows of reading instead of a long scroll. The list springs in when
  you switch categories.

- **Studio's Home is simpler.** The theme widget no longer offers colour
  swatches (Themes is one click away), Quick settings keeps only the switches
  (night light, reduce motion, high contrast), and the Browse settings cards
  use flat Material Expressive tonal icon seats instead of gradients. Undo,
  the saved profiles and Profiles & Backups are now actions of one size.

- **The classic slider is Material Expressive's.** The filled track keeps a wide
  cap at the end away from the handle and a soft edge facing it instead of
  rounding both ends into a pill, the handle stands proud of the track and is
  drawn in the slider's accent, and the stop dot sits in from the end. The thin
  sliders in Studio's settings share the same corners.

- **The Looks gallery keeps its cards small.** A half-width window now shows
  the same three looks per row as a full one instead of two oversized cards,
  and a wider window adds columns of the same size rather than stretching
  three cards across the page.

- **Studio's window follows your compositor.** It asks for server-side
  decorations and takes the answer: where the compositor draws a title bar
  (KWin/Plasma, COSMIC, labwc and Umbriel) Studio draws no bar or buttons of
  its own, and where decorations are left to the application, its own title bar
  comes back.

- Studio is its own binary: `mandara studio` starts `mandara-studio` beside it,
  so a Studio-only edit rebuilds in about a minute instead of relinking the
  shell for 41 minutes. Both binaries ship in the tarball and live in the same
  folder.

### Removed

- **The built-in plugin artwork generator is gone.** The `cargo xtask art`
  pipeline, the plugin SVG/PNG source art, cover catalog and embedded plugin
  icon images have been removed. Studio draws built-in plugin tiles natively
  from your palette and their Material glyphs.
- **Old desktop widgets and built-in cards are gone.** The hands-over-numerals, clock, ring, shape, dot-matrix, digit-box and slanted-HUD clocks; the now-playing, pocket-player, shaped-cover, side-pill and lyrics media layouts; the machine card, at-a-glance, exchange-rate and AI-usage widgets; the calendar, coming-up, date-tile, date-ticket and perpetual-calendar widgets; the profile card, quick toggles and volume/brightness sliders along with their plugin; the weather line, sentence, disc, hourly curve, ribbon, thermometer and humidity rose; and the built-in now-playing and calendar cards have been removed. Saved widgets load as a surviving kind where one fits, and the Studio Desktop page now has two tabs.
- **The Designed themes gallery is gone.** Themes → Colors & style no
  longer lists every catalog theme as its own card or row: pick a Look, a
  wallpaper scheme, or tune the palette, and the live preview shows the
  result. A config that still names a preset theme keeps loading it.
- **The wallpaper depth effect is gone.** The Wallpaper depth plugin, its
  depth model download and the `depth` commands have left the shell, and
  desktop widgets no longer sit behind the wallpaper's subject: every
  widget, the classic stacked-digits clock included, draws on top of the
  wallpaper. Existing configs load unchanged; the old depth keys are
  dropped on the next save.
- **The word, split-flap, glass-tube and binary clocks are gone.** Saved
  widgets that used them now show as stacked digits, so the time stays
  readable at a glance in every language.
- **Six plugins leave the shell.** Jannah, the Qur'an, Hadith, Radio, Sudoku
  and 2048 are gone, with their panels, sidebar cards, desktop widgets,
  settings, bundled data and downloads. The desktop's games widget (your
  Steam games) stays.
- **The Arabic-specific widget extras are gone.** Desktop widgets no longer
  offer the Hijri calendar, Eastern Arabic numerals or the Arabic-face
  clock, the clock panel has lost its Hijri dates and Eastern numerals
  switches, prayer names show in words rather than Arabic script, and the
  quote widget's three Arabic proverbs have left the built-in sayings.
  Older settings still load: those choices now read as the Gregorian
  calendar, Western digits and the classic clock. Arabic fonts and
  right-to-left layouts are unchanged.
- **Some desktop widgets, Prayer times and Arabic font settings are gone.**
  The desktop sky, shortcuts and link tiles and folders, palette, search
  field, machine tiles, halftone cover and moon calendar widgets, the Prayer
  times plugin and its adhan, and the Arabic font and OCR script settings
  were removed. Arabic remains available as an interface language. Older
  saved widgets still load and show as a surviving kind.
- **The main menu panel is gone.** Its Home, Apps & tools and Look pages, the rail, its bar right-click entry and gap clicks, its Studio Drop-down panels settings, its plugin artwork and the Kufic calligraphy it used have been removed. The sidebar and its Quick settings card stay, and existing configs still load: old menu keys are ignored, and `bar.right_click = "main-menu"` now opens the desktop menu.

## 0.52.0 — 2026-12-15

Light and dark now stay in step with the rest of your desktop, in both
directions.

### New

- **Light and dark match your desktop.** Where your desktop keeps its
  light or dark preference in GNOME's settings (`gsettings`), switching the
  shell between light and dark now sets that preference too, and apps that
  follow it, such as GTK 4, Qt, browsers and Electron apps, switch with it.
  The shell also swaps in the light or dark version of your GTK 3 theme when
  it is installed, and flips the dark-theme switch your GTK settings files
  already have. When the desktop's preference changes
  elsewhere, for example in a settings app or with `gsettings`, the shell
  follows. Apps with their own appearance setting keep it. Turn it off with
  **Studio → Themes → Match the desktop** (`theme.sync_system`).
## 0.51.1 — 2026-12-14

A maintenance release: a test that could fail at random on slower build machines is fixed. Nothing changes in the shell itself.
## 0.51.0 — 2026-12-14

Alt+Tab switches faster and back again reliably, running apps can be arranged in the dock, apps such as Telegram can be pinned again, typing in the Niri or Umbriel overview can open the launcher, and the README is shorter, with fresh desktop and Studio screenshots.

### New

- **Type in the overview.** Turn on Studio → Launcher → Type in the
  overview, and typing while Niri's or Umbriel's own overview is open
  opens the launcher with what you typed. The arrow keys still move
  through the overview, Esc and Enter close it, and your compositor
  shortcuts keep working. Leaving the overview closes that launcher, and
  starting an app from it leaves the overview too. Thanks to @ike-fyi for
  the request (#288).

### Improved

- **Smoother everyday panels.** The Translator's text box is focused when
  its panel opens, Enter translates and Shift+Enter starts a new line.
  Typing anywhere in the clipboard panel searches it, and Down moves from
  the search field to the list. Scrolling over the brightness chip in the
  bar changes the brightness. The clock widget's own settings now include
  whether the bar shows the date, and its time and date formats. Thanks
  to @linuxmobile for the suggestions (#260).

- **Drag running apps into your own order in the dock.** Apps that are
  running but not pinned can now be dragged among themselves, and the
  dock keeps that order until they quit. `mandara msg dock status` lists
  them in the same order. Dropping one on the first running slot no
  longer pins it by accident: the pinned group now ends at the edge of
  the last pinned icon. Thanks to @mqrkin for the proposal (#307).
- **A shorter README.** What sets Mandara apart and Why you'll like it
  are now quick reads, the common questions live in the FAQ, and the bar
  presets gallery stays on the website. The hero shows a greeting clock
  over violet mountain ridges, in dark and light, on the README and the
  website, and Studio's Login & Lock Screens page has a new screenshot.

### Fixed

- **Quick brightness changes on external monitors.** On a desktop whose
  monitors are dimmed over DDC/CI, dragging the brightness slider or
  scrolling the bar chip quickly now always lands on the last level you
  chose, instead of stopping a step or two short. `mandara msg
  brightness` reports an error there when no monitor answers.
- **Alt+Tab switches faster and ping-pongs reliably.** A quick Alt+Tab
  switches as soon as you let go, instead of waiting up to half a second,
  once Mandara has checked that no input method such as fcitx5 or IBus is
  running (the very first switch after login can still take the longer
  wait, and with an input method running it is still needed). The window you pick with Alt held is
  focused right away rather than after the closing animation. Tapping Alt+Tab again straight
  after a switch goes back to the window you came from, instead of
  jumping to a third window or being ignored. A slightly nudged mouse no
  longer takes the selection away from the keyboard. Thanks to @mqrkin
  for the detailed report (#308).
- **Pinning apps whose id ends in `.desktop`.** Telegram Desktop
  (`org.telegram.desktop`) and other apps whose id is `.desktop` after a
  two-part prefix can be kept in the dock again, and "Open at login" uses the right file
  for them. A pin that an earlier version saved cut short is recognised
  automatically, so there is nothing to re-pin. Thanks to @mqrkin for the
  report (#306).
## 0.50.0 — 2026-12-14

The snipping tool now lets you choose which windows to include before
taking a screenshot.

### Improved

- **Pick multiple windows in one screenshot.** Click each window to select
  it or click again to deselect it. Press Enter when ready. Gaps between
  selected windows are transparent in the PNG.
## 0.49.2 — 2026-12-13

App icons that come in only one unusual size now show up.

### Fixed

- **Icons in one unusual size.** Apps whose icon comes in only one
  uncommon size, like DevilutionX or Zed from Flathub (512 × 512 only),
  now show their icon in the launcher, the dock and elsewhere.
## 0.49.1 — 2026-12-13

The shell holds less memory behind a still wallpaper and after text recognition.

### Improved

- A still wallpaper no longer keeps an extra full-screen copy in memory on compositors other than Umbriel.
- Text recognition leaves no thread behind once it has gone idle.
## 0.49.0 — 2026-12-12

Shared GPU memory now shows next to VRAM in the system monitor and Resources.

### Improved

- **Shared GPU memory in the system monitor and Resources.** Both now show
  the memory a GPU borrows from system RAM (GTT) next to VRAM. On an
  integrated graphics chip that is the number that actually moves under load:
  the VRAM carve-out stays small while shared memory grows. In the monitor
  widget it is its own opt-in reading (*Shared memory*), so existing monitors
  look the same.
## 0.48.0 — 2026-12-12

MangoWM seeds and Hyprland workspaces behave better.

### Improved

- **MangoWM's new configs leave out `drag_tile_small`.** A new MangoWM
  user config copied from the system defaults no longer receives that
  rejected setting, including a copy the config doctor had commented out.
  Existing MangoWM configs are not rewritten.

### Fixed

- **Named Hyprland workspaces.** Hyprland workspaces that have a name and
  no number now appear on the bar, and a window stays with its workspace
  when you switch away.
- **Renamed Hyprland workspaces.** A named workspace keeps working after
  it is renamed, and a shown special workspace still hides the bar when
  one of its windows is fullscreen.
- **Workspace numbers stay complete.** A vertical bar shows the whole
  workspace number, so 12 and 123 stay distinct. Long names, including
  wide letters, stay inside their pill.
## 0.47.4 — 2026-12-12

Studio can now change the passwords of systemd-homed users.

### Fixed

- **Passwords of systemd-homed users.** Studio → Users couldn't change the
  password of an account systemd-homed manages. It now can: enter the
  current password too, and your login keyring follows the new one, so it
  still unlocks when you sign in.
## 0.47.3 — 2026-12-11

systemd-homed users now appear on the login screen right after boot, not
only after their first logout.

### Fixed

- **systemd-homed users on the first login after boot.** Until a homed
  user's home is unlocked, the system reports a stand-in shell for them, and
  the login screen left them out of the list. They are now listed from the
  first login, not only after logging out.
## 0.47.2 — 2026-12-11

systemd-homed users can now log in from Mandara's login screen and are
recognised by the lock screen, and GTK 3 apps read Mandara's colours again.

### Fixed

- **systemd-homed users on the login screen.** The greeter now lists every
  account the system knows (local, systemd-homed, directory services), not
  just `/etc/passwd`, so homed users can log in by picking their name
  instead of typing it. Every login design shows them.
- **The lock screen and main menu know homed users.** Their full name and
  home folder (for `~/.face`) now come from the same lookup, so a homed user
  no longer sees only their login name and a monogram.
- **A slow user directory no longer holds up the login screen.** Users are
  looked up in the background; the name field works right away, and when
  the list arrives it does not move your cursor or replace a session you
  already picked or a name you already typed. With no desktop session
  installed, logging in still starts your own login shell, even for a name
  typed by hand.
- **Remembered sessions follow the user you log in as.** Typing a name by
  hand, or switching to Other, now picks that user's last session, unless
  you chose one yourself.
- **GTK 3 apps read Mandara's colours.** Translucent colours in the
  generated GTK stylesheet are written as `rgba()`, which GTK 3 accepts;
  before, every GTK 3 app warned about the stylesheet and ignored those
  colours.
## 0.47.1 — 2026-12-10

Clicking a focused app in the dock now cycles through all of its open windows.

### Fixed

- **Dock focus-cycle visits every window of an app.** Clicking a focused app
  with three or more open windows now cycles through all of them in stable
  window-id order instead of bouncing between the two most recently used
  windows.
## 0.46.1 — 2026-12-04

The VPN switches in the Network panel now work instead of restarting the shell.

### Fixed

- **VPN switches no longer crash the shell.** Flipping a VPN's switch in the
  bar's Network panel restarted Mandara before the VPN was touched, so it
  never connected. The switch now connects or disconnects the VPN and shows
  *Connecting…* on its row straight away.
## 0.46.0 — 2026-12-03

Customize the lock screen with morphing password symbols, bring Steam games and non-MPRIS audio to every visualizer, and fix zero panel close-delay freezes, Esc closing the snipping tool, dock and desktop surfaces across monitor hotplug/DPMS, Arabic font syncing, Stash reliability, and Clipboard memory usage.

### New

- **Audio visualizers follow Steam games and non-MPRIS audio.** Any unmuted
  audio stream playing on a live PipeWire / PulseAudio sink (including Steam
  games and apps that do not expose MPRIS) now activates the desktop audio
  visualizers, clock audio ring, and the Media panel's **Live audio**
  spectrum, and automatically follows the active playback sink even when a
  game sends sound directly to another output device.
- **Morphing password symbols and lock-screen customization.** Typed password
  characters on both the lock screen and the login screen (`mandara-greeter`)
  now default to popping in as distinct shapes before morphing smoothly into dots
  (`lock.password_symbols = "shapes-to-dots"` and `[password].mask = "shapes-to-dots"`,
  with configurable hold time via `lock.password_shape_ms` / `[password].shape_hold_ms`),
  alongside `shapes` and `dots`. Studio → Login & Lock Screens → Lock also adds
  `lock.clock_scale`, `lock.clock_color` (`surface`, `accent`, `gradient`,
  `dim`), `lock.vignette`, `lock.field_style` (`glass`, `solid`, `outlined`,
  `underline`), `lock.field_width`, `lock.avatar_shape` (`circle`, `squircle`,
  `rounded-square`, `scalloped`), custom `lock.greeting` (supporting `{user}`),
  and custom `lock.prompt_text`.

### Fixed

- **Zero panel close delay no longer freezes the shell.** Setting
  `panels.leave_delay_ms = 0` in Studio → Bars → Drop-down panels no longer
  spins the UI thread when the pointer leaves the sidebar or a panel; it yields
  cleanly until the pointer settles outside, and Wayland pointer-leave events
  clear element hover state before firing mouse-exit callbacks. (#274)
- **Esc closes the snipping tool immediately.** Pressing `Esc` (or
  right-clicking) while snipping now closes the screenshot tool by default
  instead of leaving the compact idle toolbar behind, which required a click
  first on Hyprland before `Esc` would close it. The **Pause** button on the
  snipping toolbar still switches to the idle toolbar, and Studio → Plugins →
  Screenshot → *Escape key* (`escape = "toolbar"`) brings back the previous
  behavior. (#275)
- **Dock, desktop cards, floating panels, and Stash shelves recover across monitor power cycles and hotplug.**
  The dock now tracks output changes once fresh Wayland geometry is published,
  reopening missing or re-added monitors after DPMS sleep, suspend, monitor
  hotplug, scale changes, and delayed multi-monitor startup, while updating
  shifted monitor origins in place for smart auto-hide. Desktop widget cards,
  remembered floating panels, and open Stash shelves follow the same output
  updates and refresh cleanly when displays reconnect. (#277)
- **Stash edge-triggering, single-shelf reliability, and memory.** Stash now
  triggers only while holding or dragging rather than on bare pointer motion or
  during overview mode, keeps a single shelf window across restores and menu
  actions, serializes shelf state off the UI thread, caches decoded thumbnails
  on disk, and releases transient caches when minimized or closed.

### Improved

- **Lower Clipboard memory usage.** Large copied text entries spill to disk
  rather than staying resident, clipboard thumbnails are pre-scaled once on
  disk and shared with the Launcher instead of warmed eagerly by the bar, pipe
  reads are bounded by the configured MIME size limits, and freed allocations
  are returned promptly after trimming or closing.

## 0.45.0 — 2026-12-01

Connect and disconnect your VPNs right from the bar's Network panel.

### New

- **VPNs in the Network panel.** The bar's Network panel lists your saved
  NetworkManager VPNs (WireGuard, OpenVPN and other plugins) with a switch
  to connect or disconnect each one, without opening Studio. Connecting
  one also makes it the VPN `network vpn up` reconnects. How many are
  listed is Studio → Plugins → Network → _VPNs shown_ (4 by default).

## 0.44.3 — 2026-12-01

Desktop Widgets-tab items show again on the software wallpaper, even without a loaded image.

### Fixed

- **Desktop Widgets-tab items show on the software wallpaper.** Studio →
  Desktop → Widgets items could stay invisible on the live desktop while the
  Studio preview looked fine: they were cleared when Mandara was not drawing
  the wallpaper image, they waited on a loaded wallpaper slot, static widget
  planes dropped their shared-memory buffer after the first paint (some
  compositors then blanked the subsurface), and Fetch / Profile / Glance data
  was skipped when the notebook store was not ready. Those paths now paint
  without a wallpaper slot, keep their buffers, and fill widget data
  independently. (#268)

### Improved

- **`diagnostics frames` reports mapped Widgets-tab planes.** The report
  includes `desktop_widgets_mapped` (how many of those items currently have a
  painted plane), so a scene that carries widgets but never lays them out is
  easy to spot next to `desktop_widgets`.

## 0.44.2 — 2026-12-01

Desktop clocks and monitors show again when Mandara draws the wallpaper with GPUI.

### Fixed

- **Desktop widgets show on the GPUI wallpaper.** Studio → Desktop → Widgets
  items (clocks, system monitors and the rest painted on the wallpaper) only
  drew on the software wallpaper canvas. When that canvas was off or had
  fallen back to GPUI (`MANDARA_WALLPAPER_RENDERER=gpui`, or after it failed),
  the Studio preview still showed them and Cards & visualizers still worked,
  but the live desktop stayed empty. The GPUI wallpaper now paints those
  widgets with the same painters. (#268)

### Improved

- **Clearer GitHub issue forms.** New issue opens a chooser for bug, feature,
  improvement, collaboration, documentation, performance, compositor,
  translation and plugin reports, with contact links for security, docs and
  Discord.
- **`diagnostics frames` names the wallpaper renderer.** The report includes
  `wallpaper_renderer` (`software` / `gpui` / `none`) and `desktop_widgets`
  (how many Wallpaper-plane widgets the software scene last carried). A
  software→GPUI fallback also clears the old `desktop_passes` counters, so a
  leftover non-zero count cannot be mistaken for the software path still
  running.

## 0.44.1 — 2026-11-30

Templates uses the same page tabs as the rest of Studio.

### Improved

- **Templates uses the same page tabs as Themes.** Studio → Templates now
  has the underlined tab bar shared with Themes, Desktop and Login & Lock,
  instead of a separate segmented switch.

### Fixed

- **Arrow keys stay on Studio's page tabs.** Moving through Templates (and
  every other underlined tab bar) with the arrows no longer jumps focus into
  an editor; Enter, Space and click still open the tab as before.

## 0.44.0 — 2026-11-30

Software dimming now reaches fullscreen windows, has a wider range, and brightness can live on the bar.

### Improved

- **The software range is three times the hardware floor.** With a 1% floor
  the backlight still stops at 1%, but the slider now fades gradually through
  0–3% instead of only 0–1%. Hardware ramps continuously up to that ceiling,
  so it never jumps when the overlay ends.
- **Brightness can live on the bar.** Add the _Quick settings_ plugin to your
  bar items for a sun chip with the current percentage; its sun turns the
  accent colour while dimming is software-based, and clicking it opens the
  sidebar's quick settings.

### Fixed

- **Software dimming now covers fullscreen windows.** While the toggle is on,
  the shell surfaces use the overlay layer, so a fullscreen game or video
  can no longer sit above the dimming tint. (This also puts the bar above
  fullscreen windows, the same as the existing _over fullscreen_ option.)
- **Desktop right-click on Niri when a Nix rule matched desktop too.** Mandara's
  Niri drop-in now also sets `place-within-backdrop false` on `mandara-desktop`
  (and the desktop menu / edit surfaces), so a combined
  `mandara-(wallpaper|desktop)` backdrop rule no longer swallows desktop
  clicks. Only the passive `mandara-wallpaper-backdrop` copy stays in the
  Overview backdrop.

## 0.43.0 — 2026-11-29

Updates now bring the login screen along with the shell.

### Improved

- **`mandara update apply` refreshes Mandara Login too.** When the login screen is already in use, the update installs its new binary there as well (asking for authorization once per version), so fixes take effect at the next login without a separate command. Fresh installs already set up Mandara Login as before.

## 0.42.2 — 2026-11-29

The brightness slider now makes its software dimming range visible.

### Improved

- **The brightness slider shows which part is software-based.** With software
  dimming on, the quick-settings slider tints the range below the hardware
  floor, puts a tick at the floor, and says how much of the current dimming
  comes from the overlay — so one slider is still one slider, but its two
  ranges are easy to see.

## 0.42.1 — 2026-11-29

Niri logins no longer print systemd's deprecated `import-environment` warning.
The repository now ships Code of Conduct, Contributing and Security guides.
The shell no longer scans every installed app on the UI thread at startup.

### New

- **Community policy files.** `CODE_OF_CONDUCT.md`, `CONTRIBUTING.md` and
  `SECURITY.md` are in the repository root, with links from the README.

### Fixed

- **Niri login no longer prints the systemd `import-environment` deprecation
  warning.** Mandara Login's session handoff imports the login environment the
  supported way; Niri's own session wrapper is left untouched. Refresh the
  installed greeter to get the fix.
- **Faster shell start on slow disks.** The dock no longer lists every
  `.desktop` file (and resolves each icon) on the UI thread before the bar
  can paint. App discovery runs in the background when the dock is on, and
  the plugin registry is built before the UI event loop starts. When that
  catalog finishes, a window that only then gets its desktop id is not
  treated as recently closed.

## 0.42.0 — 2026-11-29

App templates and the native app switches now have one place in Studio, with
their details and controls together on each card.

### New

- **Templates have their own page in Studio's sidebar.** The app-template catalog opens straight away, without pagination. Clickable category chips narrow the list. A switch at the top moves between the catalog, **Mandara apps**, **Template sources** and **Your templates**, with the editor above the cards. Native app switches moved here from Themes; ordinary theme choices stay there. Each template card keeps its details inline and adds an enable switch that applies immediately. Catalog entries already in Your templates are hidden here.

## 0.41.2 — 2026-11-28

The brightness slider now reaches into a software dimming range below the
hardware floor, and Niri workspace scrolling shows the wallpaper again
instead of a grey backdrop.

### New

- **Software dimming below the hardware brightness floor.** Turn on _Studio →
  Displays → Software dimming_ and the one brightness slider keeps working
  past the backlight's lowest step: hardware stays at the floor and a soft
  overlay supplies the rest. It also works on machines with no backlight,
  dims the lock screen, and shows a _Software dimming_ note whenever the
  range is overlay-based.

### Improved

- **Task progress tells PR hand-offs apart from user decisions.** A progress
  task labelled `(waiting for PR)` now shows an "Awaiting PR" pill and a
  steady accent light instead of the amber "Waiting" state, so finished work
  waiting to be merged no longer reads as stalled.

### Fixed

- **The console stays dark around login, restart and shutdown.** Mandara's
  login compositor, every Wayland and X11 session, and power actions keep the
  login VT in graphics mode until the graphical display takes over. Refresh
  the installed greeter to get the login part.
- **The user-decision light wins over a pending PR.** The bar chip shows the
  amber waiting light when both kinds of task are on the board.
- **Software dimming stays accurate on machines without usable DDC/CI.** A
  queued external-monitor request no longer counts as working hardware, and
  the backlight's own read-back no longer overwrites the slider's request.
- **The installer compares the compositor greetd actually runs.** A Niri or
  Hyprland login is no longer judged against cage's command.
- **Niri no longer shows a grey gap when scrolling workspaces.** Mandara keeps
  a passive wallpaper copy in Niri's Overview backdrop, so workspace and tile
  navigation show the wallpaper again instead of the default grey — without
  taking desktop right-clicks away from the interactive wallpaper.

## 0.41.1 — 2026-11-28

The progress board keeps active work when it needs to drop a task.

### Fixed

- **A full progress board no longer evicts active work before waiting tasks.**
  When every task is active, a task waiting for the user is trimmed before a
  running one; an all-running board still drops the oldest task.

## 0.41.0 — 2026-11-28

The task progress light redraws with less work each frame.

### Improved

- **Task progress redraws do less work.** The animated bar light reuses its
  size and brightness settings and its gradient fills between frames instead
  of reading and rebuilding them on every frame.
- **Progress tasks can report activity without faking progress.** Scripts and
  agents can call `mandara msg progress touch <id> [label]` to show they are
  still working: the running light keeps animating and elapsed time keeps
  counting, without a stall warning.
- **Progress tasks can say they are waiting for the user.** `mandara msg
  progress wait <id> [label]` holds the light steady amber instead of
  breathing, keeps the value and elapsed time, and never stalls. A later
  `progress touch` resumes the same task.

## 0.40.0 — 2026-11-26

The task progress chip keeps a quiet light in the bar between tasks.

### Improved

- **Task progress light.** The built-in progress chip uses one visual language:
  a soft breathing light while a task runs, a dim row when idle (when
  `show_when_idle` is on), and solid green or red cells for finished and failed
  tasks. Cell size, spacing, breath period and brightness are settings in
  Studio → Plugins → Task progress.

## 0.39.0 — 2026-11-26

On MangoWM, Overview can open the new workspace overview from 0.19.

### Improved

- **MangoWM workspace overview.** Studio → Compositor chooses whether Overview
  (hot corner, bar middle-click, `compositor overview toggle`) opens the classic
  packed-card overview or MangoWM 0.19+'s draggable workspace overview
  (`all` / `occupied` / scrolling). Optional gap, scroll direction and dim
  opacities go into the generated drop-in when set.

## 0.38.9 — 2026-11-26

Third-party plugin views size meters correctly, animated plugins may refresh
faster with full motion, and the task progress bar can show a quiet ring while
idle.

### Fixed

- **Plugin meter width.** Third-party plugin meters honour a set width instead
  of always stretching full width, including widths below the former
  40-pixel minimum. (#248)

### Improved

- **Plugin refresh interval.** `refresh-ms` can go down to 33 ms with full
  motion; reduce motion still floors at 250 ms. (#249)
- **Task progress idle ring.** When nothing is running, the bar can draw a
  quiet ring (`show_when_idle` under `[plugins.settings.progress]`). (#250)

## 0.38.8 — 2026-11-26

The changes in this release, taken from its commit history.

### Changes

- Keep the overview wallpaper at full resolution (#247).

## 0.38.7 — 2026-11-25

Desktop right-click works again on Niri when an older rule still put the
wallpaper in the Overview backdrop, and the cursor no longer flickers when
you cross onto empty desktop.

### Fixed

- **Desktop right-click menu on Niri (again).** Mandara's Niri drop-in now
  sets `place-within-backdrop false` on `mandara-wallpaper`, so it overrides
  an earlier `true` left in a copied drop-in or a Nix config. Backdrop
  layers ignore all pointer input; without the clear, right-click never
  reached the desktop menu even after Mandara stopped writing `true`.
- **Glitchy cursor over the wallpaper.** The software wallpaper canvas only
  sets the default cursor shape when the pointer enters a canvas root, and
  skips a repeat set during the same enter so the sprite is not rebuilt for
  nothing. Leave and destroying the canvas clear the cache so the next enter
  still replaces a text or resize cursor from another client, even when the
  compositor sends no Leave for the old surface.

## 0.38.6 — 2026-11-25

The changes in this release, taken from its commit history.

### Changes

- Show wallpaper on Umbriel overview (#245).

## 0.38.5 — 2026-11-25

The changes in this release, taken from its commit history.

### Changes

- Silence Hyprland start-hyprland watchdog warning (#242).

## 0.38.4 — 2026-11-25

Brightness on amdgpu tracks the real panel level again, and Mandara Login no
longer shows Hyprland's start-hyprland watchdog toast at the greeter.

### Fixed

- **amdgpu brightness steps and percentage.** Mandara reads the panel level
  from sysfs `brightness` (the same linear scale logind writes), not
  `actual_brightness`. On amdgpu that second file is a non-linear panel
  curve that never reaches max, so up/down looked stuck or jumped to the
  floor and full brightness showed about 89%. External changes (including
  `brightnessctl`) still drive the OSD: the watcher keeps polling
  `actual_brightness` for notifications, then re-reads `brightness` for
  the value. The quick-settings and sidebar sliders share this path. (#240)
- **Hyprland login-screen watchdog warning.** The generated Mandara Login
  Hyprland config (`/etc/mandara/greeter-hyprland.lua` or `.conf`) sets
  `misc.disable_watchdog_warning = true`, so boot no longer shows "Hyprland
  was started without start-hyprland" when greetd launches Hyprland directly.
  Re-run `sudo mandara greeter install --compositor hyprland` to refresh an
  existing install. (#241)

## 0.38.3 — 2026-11-25

Desktop right-click works again on Niri, Hyprland shows wallpapers instead of
a black hole, Mandara Login no longer flashes a TTY into the session, and the
launcher can focus a running app instead of starting another one.

### Fixed

- **Desktop right-click menu on Niri.** Mandara no longer puts the wallpaper
  in Niri's Overview backdrop (`place-within-backdrop`). That rule made Niri
  ignore all pointer input on the wallpaper, so the desktop context menu never
  opened on software-canvas and GPUI wallpaper setups alike.
- **Black wallpaper on Hyprland.** The wallpaper layer turns blur off, and on
  Hyprland the canvas root stays an opaque black under the wallpaper planes so
  Hyprland still composites those subsurfaces (a fully transparent root left a
  black hole). Live wallpapers keep a transparent root so the scene shows
  through.
- **TTY flash after Mandara Login.** Wayland sessions start through
  `mandara greeter handoff`, which keeps the login VT in graphics mode, blanks
  it and redirects session stdio away from the console before `exec`ing the
  compositor — so greetd's text-mode reset between greeter and desktop no
  longer flashes a terminal.

### New

- **Launcher: focus a running app.** Studio → Launcher → Starting apps →
  **Already-open apps** (`[launcher.launch] running_apps = "focus"`) focuses
  the app's most recently used window instead of starting another instance.
  Shift+Enter or Ctrl+Enter still launches; desktop actions always launch.
  Per-app override: `[launcher.overrides.<id>] running = "launch"|"focus"`.
  Matching honours `[apps] id_map`. `mandara msg launcher run --dry-run`
  reports `focus: …` when it would switch. (#238)

## 0.38.2 — 2026-11-23

The changes in this release, taken from its commit history.

### Changes

- Isolate admin setup-and-run test from real install (#237).

## 0.38.1 — 2026-11-23

Plugin desktop widgets refresh when their settings change, and the desktop
right-click menu works when Mandara draws the wallpaper with GPUI.

### Fixed

- **Third-party desktop widgets follow plugin settings.** Changing a value
  under Studio → Plugins or with `mandara msg config set /plugins/settings/…`
  updates that plugin's desktop widget at once (no `plugins reload` and no
  short `refresh-ms` poll). (#234)
- **Desktop right-click on the GPUI wallpaper.** When the software wallpaper
  canvas is off or unavailable (`MANDARA_WALLPAPER_RENDERER=gpui`, or a
  fallback after the canvas fails), the GPUI wallpaper layer takes
  right-clicks again and opens the desktop context menu (ring or list),
  including hold-to-drag on the ring. That restores the menu on setups such
  as some NixOS / Niri sessions where only the GPUI wallpaper was running.

## 0.38.0 — 2026-11-23

Apple-grade dock polish: freestanding icons, snappier springs, and live Studio / `mandara msg` knobs.

### Improved

- **Dock icons stand on their own.** Freestanding app icons (no per-icon
  plate or soft halo), a larger default size (56 px), snappier spring feel
  presets (Crisp / Fluid / Taut / Off), optional auto-squircle baking into a
  disk-cached 128×128 atlas, and click behaviour (focus/cycle or
  minimize/restore). Studio → Dock and `mandara msg dock status` expose the
  new settings live.

### Fixed

- **Dock clicks and icon baking.** Focus/cycle advances past the focused
  window (and wraps), minimize/restore acts on every open window of the app,
  icon atlas work stays off the UI thread with a shared in-process cache, and
  the dock's input mask only keeps tooltip headroom while something is
  hovered.
- **Dock auto-squircle cache writes.** Atlas tiles encode as PNG correctly
  (temp files no longer lose their format), idle docks wake when a bake
  finishes, and paints no longer stat the cache on the UI thread.

## 0.37.1 — 2026-11-22

Default fonts and opt-in system font sync, plus robustness and performance fixes across the shell, greeter, Studio, compositor drivers and vendored GPUI (Wayland buffer scale, lock screen, config safety, services, idle wake-ups, memory).

### New

- **Default fonts match Studio's Families.** New installs use _Inter_,
  _Alexandria_ (UI display and Arabic) and _CaskaydiaCove Nerd Font Mono_.
  When that Nerd Font is missing, the shell substitutes another installed
  Nerd Font mono (or Cascadia / JetBrains Mono). Studio → Maintenance →
  Mandara fonts warns and can Download / install CaskaydiaCove from the
  official Nerd Fonts archive into `~/.local/share/fonts/mandara`, then
  refreshes the font cache.

- **System font sync (opt-in).** Studio → Typography → System fonts can push
  Mandara's interface and monospace faces to fontconfig (and browsers that
  follow it), GTK, Qt and KDE, with a master switch and per-target toggles.
  Off by default; turning a target off restores what Mandara changed.

### Fixed

- Batch-integration review follow-ups: Studio sees monitors again without the
  shell's overlay map; dim overlays clear after an unplug; `sudo mandara
  greeter apply-config` accepts public root-owned drafts; a system CaskaydiaCove
  counts as installed; Qt font sync writes a quoted INI string; audio reconnects
  as soon as Pulse is back; turning clipboard persistence off deletes the file
  immediately; font-sync ownership survives unreadable records; polkit, sleep
  inhibitors, tray registration and notification expiry handle the edge cases
  CodeRabbit flagged on the review stages. Boot-theme and marketplace installs
  keep previous versions when a rollback fails; install temp dirs are 0700;
  GRUB menus publish beside their resolved target; confined tree copies check
  ownership on every file; FreeBSD builds gate Linux `openat2`; wallpaper size
  tests match the pixel budget.

- **The bar no longer vanishes for good on Umbriel and other wlroots
  compositors.** A window with a half-pixel size at a 2× buffer scale made
  the compositor drop Mandara's connection, taking the bar, wallpaper and
  lock screen with it. Sizes are now whole pixels, and if the connection is
  ever lost the shell exits so its supervisor restarts it, instead of
  spinning at full CPU and flooding the journal.

- Log lines no longer flash on the login screen's console between signing in
  and the desktop appearing. When Mandara runs on a text console its logs go
  to the journal instead (`journalctl -t mandara`), and the console is
  cleared once the session starts. Terminals and pipes still get logs on
  stderr.

- A tray app, Bluetooth device or sound server that stops answering no longer
  freezes the tray, the Bluetooth panel or the volume controls: every call has
  a time limit, and lost connections (Bluetooth agent, polkit agent, sleep and
  lock watchers, audio, privacy indicators, clipboard history) reconnect with
  growing delays instead of staying dead or retrying in a tight loop.

- Bluetooth pairing prompts for PIN or passkey display update in place, only
  an explicit _Accept_ confirms a pairing, and the agent re-registers itself
  when BlueZ restarts. The same goes for the polkit password prompt.

- Opening a link or a drive no longer blocks the shell, and a lock request
  with no lock screen listening reports an error instead of doing nothing.

- Notification images and the clipboard history are stored private to you,
  written less often, and old notification images are cleaned up.

- Notifications that expire on their own are now reported as expired to the
  app that sent them.

- Mandara idles quieter: the power and sleep watchers no longer spin or poll,
  Bluetooth no longer rebuilds its state on every scan result, and the
  notification housekeeper sleeps until it has something to do.

- Playing audio in the background no longer stops the screen from locking: with _Stay awake while media plays_ on, media holds back turning the screens off and sleeping, but the session still locks.

- A notification that replaces another one (volume, brightness, progress, now playing) stays for its full time instead of vanishing early.

- The fade overlay no longer stays up on compositors that cannot turn screens off, and a fade is cancelled when something starts holding the idle stages back.

- If the idle watcher cannot connect to the compositor, it retries with a growing delay instead of reconnecting on every shell update.

- Links in notes, feeds and clipboard previews open only for `http`, `https` and `mailto` addresses, and opening one no longer freezes the shell while the desktop portal answers. Files with `#`, `?`, `%` or spaces in their name open from the launcher.

- A video wallpaper whose decoder failed once tries again after 30 seconds instead of staying on its poster until you change it. Notification icons that point at a file that is written a moment later now show up. Calendar reloads that overlap no longer let an older result overwrite a newer one. Files dropped on a stash shelf are readable only by you.

- A plugin that answers every reply with a new request is slowed down instead of waking the shell 125 times a second.

- **A frozen shell restarts by itself.** When Mandara is started by its supervisor (the plain `mandara` command, which is what your session runs), it now checks every few seconds that the shell's interface still answers. A shell that spins at full CPU or deadlocks is killed after about 30 seconds and restarted like after a crash, instead of leaving you with a dead bar. Turning off _Restart automatically after a crash_ in Studio → General leaves a frozen shell alone.

- Stopping the supervisor (log out, `systemctl stop`, Ctrl-C) no longer hangs on a shell that ignores `SIGTERM`: it is killed after 8 seconds. A stop that arrives while the supervisor is waiting to restart a crashed shell now ends it right away instead of starting one more shell first, and a shell that asks for a restart on every start is slowed down instead of respawning in a tight loop.

- A stuck shell can no longer pile up threads from `mandara msg` or Studio: the control socket serves at most 32 requests at once, refuses oversized or too-slow requests, answers "too busy" or "did not answer in time" instead of waiting forever, and is only accessible to you.

- A second `mandara studio` now brings the open Studio forward even when another client is stuck on its socket, and two Studios started together no longer race for it.

- The idle shell no longer wakes up every 30 seconds to compact its memory unless something freed a meaningful amount of it.

- A wallpaper file name or a community theme name can no longer smuggle extra lines into the app themes Mandara writes (kitty, Neovim, GTK, Qt, Kvantum, Firefox, Vesktop and the rest): line breaks and comment endings in the name are neutralised, so a downloaded wallpaper cannot make another app run code.

- App themes keep a config file's Windows (CRLF) line endings instead of rewriting the whole file on every theme change, and backups of your configs are never written through a symlink someone placed at the backup path.

- Light-only themes no longer get dark-mode OLED black applied when the shell asks for a dark palette, and theme lookups (login screen, menus) re-read your theme folder only when its files change, so they cost far less.

- A wallpaper that crashes the image decoder no longer leaves later theme changes waiting for it, and the message for an interrupted theme write whose backup is gone now names the files involved and how to continue.

- If Mandara is killed in the middle of a two-file shortcut change, the next shortcut edit puts the half-written files back from their recovery copies instead of leaving a mismatched pair.

- **One odd event no longer stalls the bar.** A malformed event or error line from niri or Umbriel is skipped and logged once instead of dropping the connection and reconnecting in a loop. If your Umbriel does not know one of the event families Mandara asks for, Mandara stops asking for it and follows the rest.

- **A stuck compositor command no longer hangs Mandara.** River commands and `umbriel msg` fallbacks give up after two seconds, River's connection setup is bounded the same way, and oversized or endless replies are cut off.

- **niri actions with arguments that are not JSON now say so** instead of silently running with no arguments.

- Dropping something onto a Stash shelf, or dragging one out, can no longer disconnect the whole shell when the other program offers only a move: the drop is just refused. Dragging out to a program that only copies leaves the items on the shelf, even with _Move items out_ on, since nothing was moved.

- Dragging a large picture or long text out of a shelf no longer freezes the shell while the other program reads it, and pasting while the compositor is busy no longer crashes it.

- A window whose drawing keeps failing (an output that is switched off, a lost compositor connection) now retries more and more slowly, down to once a second, instead of sixty times a second with an error each time; the shell also shuts down cleanly after a lost connection.

- After a GPU reset the shell keeps answering the compositor while it waits for the GPU to come back, trying again every few seconds instead of freezing for a third of a second per try.

- Idle wallpaper-transition and path-drawing memory is given back about a second and a half after the last frame that used it, even when nothing else redraws, and a transition no longer gets rebuilt whenever the bar's progress rings change size.

- A wallpaper change effect no longer makes every other drawn shape in a frame take half as much memory again.

- **Studio no longer hangs on a stuck helper.** Administrator actions, update
  jobs, theme downloads and wallpaper jobs give up with a clear error after a
  deadline instead of waiting forever, and a stuck monitor-brightness write no
  longer freezes that monitor's slider.

- **Installing the helper from Studio uses the running program.** The root
  helper is installed from the exact binary that is running, not from a path
  that could be swapped after you approve the prompt.

- **A failed password no longer leaves a half-made account.** Creating a user
  whose password can't be set removes the new account again; typed passwords
  are wiped from memory once used.

- **Boot look and symlinked configs.** A bootloader config that is a symlink
  (for example one kept in a dotfiles repository) stays a symlink through an
  apply and a restore. The staged theme folder must belong to the account that
  asked, and is read without following links. Staging a generated image
  replaces the splash, GRUB theme and Limine wallpaper together or not at all,
  and an unpinned theme download gives up after fifteen minutes.

- **Plugin installs are all or nothing.** A failed or interrupted install or
  update leaves the previous version in place; archives with a huge number of
  files are refused, and a release whose `SHA256SUMS` doesn't list the archive
  is refused.

- **Wallpaper generator and WebP renders are capped at 7680×4320 pixels** in
  total, so a huge custom size can't use several gigabytes of memory; a larger
  custom size is shortened, and `WxH` over the cap is refused on the command
  line.

- **Plugins.** A manifest whose `entry` is an absolute path or contains `..`
  is rejected, and the compiled-plugin cache keeps only the 64 most recently
  used builds.

- **Language packs are read into memory instead of mapped**, so overwriting a
  pack file while Mandara runs can no longer crash it.

- **`install.sh`** accepts plain HTTP only for a real loopback mirror, and
  never builds its work folder from an unset `HOME`.

- **Startup is faster with a wallpaper theme.** The wallpaper's colours are
  worked out in the background and fade in instead of delaying the first
  frame, and a compositor that keeps closing the wallpaper surface is retried
  with growing waits instead of in a tight loop.

- **Plugin folders with spaces or special characters** now open correctly from
  Studio.

- **Switching to Mandara Login is all-or-nothing.** If enabling greetd fails halfway, the display manager you had is enabled again and the files that were written are put back, instead of leaving a machine with no login screen. Going back to your old manager rolls back the same way.

- **The login screen starts faster and no longer freezes.** Profile pictures are decoded in the background (and oversized or odd files are ignored), and Shut down, Restart, Suspend and Hibernate no longer lock the screen while the command runs; a failure shows a message.

- **The login screen rests when idle.** After the idle time it redraws about ten times a second instead of every frame, using far less power until you touch the mouse or keyboard.

- **A stuck login service can't hang the login screen.** A greetd that stops answering ends in an error after two minutes and the next attempt starts on a fresh connection; pressing Escape during sign-in discards the abandoned attempt's late answer; passwords are wiped from more of the buffers they pass through.

- **Installing a login-screen design from Studio is safer.** The root helper only reads a draft you own, never follows a link to a file you can't read, and refuses oversized or special files; the draft is saved atomically, and typing in a text field saves once you pause instead of on every keystroke.

- **The restore-previous-manager record is protected.** It is kept in the root-only backup folder and validated before use.

- **The no-session fallback uses your own login shell** instead of the login screen's.

- **Importing settings can no longer grant plugin permissions.** An imported
  file, a full profile or a hand-made profile now keeps the plugin
  permissions and the on/off state of plugins you already have; permissions
  are only given in Studio → Plugins.

- **A settings file with one bad value no longer resets everything.** Mandara
  keeps every value it can read, puts the others back to their defaults, tells
  you which ones, and keeps your original file next to it
  (`config.toml.invalid-…`). Settings a newer version added are kept when an
  older one saves.

- **A settings change that can't be saved is no longer lost silently.** Mandara
  retries, and if it still fails it shows a notification that opens Studio.

- **Import, profiles and backups are safer.** Studio no longer freezes while
  importing a settings file or writing the support report; two profiles whose
  names look alike (“Work” and “work!”) can't overwrite or delete each other;
  backups follow symlinked dotfiles, skip regenerated files and keep only the
  last 20; Maintenance repair, restore and factory reset check the file the
  way the shell does and write it under the same lock as a save.

- **Fixing your compositor config is safer.** Retiring conflicting lines
  changes all files or none, keeps Windows line endings, refuses lines that
  changed since the scan and no longer waits forever for a stuck checker; the
  include line is only taken back if you haven't edited the file meanwhile;
  Config doctor reports a rollback that failed instead of claiming success
  and keeps 20 backups.

- **Downloaded fonts are checked.** Studio installs fonts from a pinned
  release and refuses a file whose checksum differs.

- **Smaller fixes.** Setting a default app or an autostart entry no longer
  replaces a file Mandara couldn't read; autostart ids can't point outside
  the autostart folder; with no home folder Mandara writes nowhere instead of
  into `/tmp`; saving no longer waits forever on another process's lock;
  the theme list is read once instead of on every lookup.

- **The lock screen can no longer get stuck on "Checking…".** If the password
  check hangs, the lock screen gives up after 30 seconds and says so, and
  you can press Esc to cancel a check that is taking too long. If the check
  itself crashes, you get a clear message and can try again.

- **The screen locks at once.** The lock is requested before the lock
  screen's look (wallpaper, widgets, fonts) is loaded, so a slow disk or a
  broken wallpaper can no longer delay it. Until the look is ready the screen
  is plain black.

- **A lock screen that keeps crashing is replaced by a plain one.** After
  five crashes in a minute Mandara starts a bare lock screen with the default
  look instead of leaving the screen without one. If that fails too, the
  session stays locked and `mandara msg lock` from a TTY starts a new one.

- **The lock screen clock shows seconds on time and no longer wakes the
  computer every second for nothing.** The idle lock screen now wakes only
  when the clock changes: once a minute, or every second when the clock or a
  widget shows seconds.

- **Restarting the shell while the screen is locked no longer forgets the
  lock.** Video wallpapers and widgets stay stopped behind the lock screen,
  and the unlock is noticed when you enter your password.

- **Your password is wiped from memory more thoroughly,** on the lock screen
  and in the authentication dialog, including characters you typed and then
  deleted.

- **The lock screen uses less memory and CPU.** Outputs that stay black no
  longer build a copy of the wallpaper, text is no longer copied on every
  frame, a stalled keyboard no longer replays a burst of repeated keys, and
  unplugged keyboards and mice are released properly.

## 0.37.0 — 2026-11-22

Mandara speaks Italian: Studio, the shell and Mandara Login all follow
_Italiano_ (`it_IT`).

### New

- **Mandara speaks Italian.** Choose _Italiano_ in Studio → General →
  Language, or follow the system language (`it_IT`). The shell, Studio and
  Mandara Login are translated, and the Qur'an plugins show the Piccardo
  Italian meanings.

## 0.36.0 — 2026-11-20

Studio can randomize the wallpaper change effect on every switch, so transitions no longer stay stuck on one style.

### New

- _Studio → Wallpaper → Fit & effects_ (and _Motion → Wallpaper change_) has **Random transition each change**: each wallpaper switch picks a different effect; your chosen transition is kept for when the toggle is off. Slideshows that use their own transition are unchanged.

## 0.35.3 — 2026-11-19

Qt and KDE Mandara colour schemes keep readable text in Dolphin and friends, and logging out of Niri quits the compositor cleanly so the greeter can take the next login.

### Fixed

- KDE / Qt Mandara colour schemes include Plasma `ColorEffects` groups, keep View / Window / Header text at WCAG AA contrast, and selecting Qt theming points qt6ct / qt5ct at Mandara's palette — Dolphin folder labels and other Qt text stay readable on dark surfaces. (#207)
- Log out on Niri (and Hyprland / Sway) asks the compositor to quit first instead of only calling logind `Session.Terminate`, so `niri.service` stops cleanly and the greeter accepts the next login. (#209)

## 0.35.2 — 2026-11-18

The lock screen stays up on fractional-scale MangoWM, idle locking no longer panics when the fade overlay closes, Community lists the third-party plugins you already have, and Develop no longer treats marketplace installs as your work-in-progress.

### Fixed

- On fractional output scales (for example 1.5×), the lock screen attaches buffers at scale 1 with a viewport destination, so Wayland no longer rejects a buffer that is not divisible by an integer scale. (#205)
- Closing the idle fade overlay before lock uses a window refresh instead of `request_animation_frame` outside paint, so automatic locking no longer panics the shell. (#205)
- Studio → Plugins → Community shows installed third-party plugins on this system even when GitHub has nothing new to list, and reopening Community starts its search immediately.
- Studio → Plugins → Develop's badge and Validate list only `plugins-dev` work; marketplace installs stay on Community and Installed.

## 0.35.1 — 2026-11-18

The audio panel shows the Bluetooth codec, Discover shelves third-party plugins, Looks no longer leave a tall bar behind, and volume / KDE colour sync are clearer.

### New

- The audio panel shows the negotiated Bluetooth codec beside the device name. Thanks [@tekwiz99](https://github.com/tekwiz99). (#203)

### Fixed

- Studio → Plugins → Discover lists third-party plugins on their own shelf, not only under New & updated.
- Switching from a tall bar Look (Expressive, Taskbar, …) to a plain Look no longer keeps the tall height.
- Volume keys stuck at 100 % with “Allow above 100 %” on: Studio explains that a compositor bind (often `wpctl -l 1.0`) can cap them, and Mandara’s skipped-bind notes say how to fix it. (#201)
- KDE / Plasma Mandara colour schemes include the inactive header group so Dolphin and other apps keep readable text on dark headers. (#201)

## 0.35.0 — 2026-11-17

Community plugins gain scoped file reads, online thumbnails and live wallpaper controls in Studio.

### Improved

- Community plugins can read files in folders you approve, fetch bounded images from approved HTTPS hosts, and refresh launcher results when a reply arrives. Studio can suggest Steam Workshop folders for approval and start or stop plugin live wallpapers through the shell. Revoking access cancels older requests even when the same permission is quickly restored. (#196)

### Fixed

- Bluetooth catches up with adapter and device state after waking from sleep, even during a burst of discovery signals. Temporary read failures preserve the last known state, and `bluetooth refresh` rereads it without restarting the shell or connecting devices. (#200)
- Plugin cards use one compact Update button, with actions that wrap inside their cards. Updates recheck release downloads, retire stale offers and keep installed plugins when a repository or release becomes unavailable.
- The dock explains when Hide is unavailable because the compositor cannot minimize windows, including on Niri. (#198)

### Under the hood

- Fresh builds fetch pinned Git dependencies through Git itself, avoiding the embedded client's download failure on Nix runners.

## 0.34.1 — 2026-11-16

The shell recovers from unexpected display shutdowns, and Studio makes community plugins easier to browse and manage.

### Fixed

- The plugin store shows released names and descriptions before installation, keeps one card per marketplace plugin, and asks for missing permissions after installation. Update buttons appear only for newer releases and stay inside their cards; background refreshes preserve existing entries.
- Studio remembers its window size when reopened.
- An unexpected display-loop shutdown no longer quietly stops the shell's restart supervisor. Warnings and crash errors also reach the system journal when the desktop discards terminal output, keeping non-English text intact when long messages are shortened.

### Under the hood

- Nix checks and cache builds reserve memory for the hosted job agent, keep compiler memory pressure within Nix's own process group, and record resource diagnostics. Full release optimization is preserved.
- Command cleanup checks handle a child disappearing during inspection, avoiding a spurious failure on busy runners.
- The demo sandbox keeps Mango's config in its native home-based location, so display changes pass the same configuration checks as a normal session.

## 0.34.0 — 2026-11-15

Studio refinements, optional bar and dock effects, richer third-party plugins, and a responsive launcher.

### New

- Bar items can be live chips: Resources shows labelled numbers, tiny live graphs or one inline chart of CPU and memory; Notifications shows your latest notification and the count; Network shows the network name and signal; Bluetooth shows your connected device and its battery. Pick a look under _In the bar_ in each plugin's settings, or with `mandara msg bar display`; nothing changes until you do.

- The dock can be made of liquid glass, lift or highlight the icon under your pointer, glow under running apps and show app names after a delay you choose. The taskbar gains a glass tray, app names, window counts, a raised focus style and coral for apps that need you. All of it is off until you pick it.

- A fine grain texture for Studio, cards, bars, the launcher, panels, the dock and the taskbar, each with its own style (fine, film, paper fibre or speckle), strength, size, contrast and colour, kept subtle. Find it under Themes → Components → Grain; it is off until you pick a style.

- Third-party plugins can play live wallpapers, such as Wallpaper Engine scenes, with `linux-wallpaperengine` installed. Grant a plugin your Workshop folder once and it can show every project inside it, with titles and previews. Live wallpapers are a separate permission, start only when you click, pause when the desktop is hidden, and stop when you choose another wallpaper. Desktop widgets stay above them.

### Improved

- Studio's About, Maintenance, Profiles & Backups, Privacy, Date, Time & Location, Power & Idle, Network & Bluetooth, Audio & Media, Dock and Plugins pages share one calmer design: every page has a header that says what it is for, settings sit in grouped lists divided by fine lines, and states show as a small dot instead of coloured badges. Page names are now in Title Case.

- The Plugins page keeps its tabs, search and categories in one toolbar, and its categories in a single row that scrolls.

- The lock screen's design picker shows the same six previews as the login screen.

- About shows the latest five releases under What's new and keeps only those in memory; the full history is a click away.

- Typography opens with a live specimen of your interface, display, Arabic and monospace fonts, drawn in each face at your weight and size.

- In right-to-left languages Studio's close button sits at the outer edge of the title bar.

- Studio → Input now offers every keyboard layout and variant your system has, including the rarer ones such as Arabic (ErgoArabic), Arabic with 4th-level extensions and Sun Type 6/7, marked _Extra_; searching a variant's name, like “ergoarabic”, finds its layout.

### Fixed

- Plugin live wallpapers follow pause rules with either wallpaper renderer. Pending scenes cancel when superseded, and renderer helpers stop after a shell crash.

- Parallel Config doctor checks no longer collide when creating their private runtime folders.

- Scrolling list views in third-party plugins no longer flicker back to their first rows after you stop scrolling.

- When KWin is installed without Plasma's login session, `mandara setup --compositor kwin` and the installer now explain why the login screen can't offer it and name the package to install, and setup says when `--autostart` is needed for Mandara to start inside Plasma.

- The launcher stays responsive while a slow network or external drive loads recent files, usage history, wallpapers, or the app and icon catalog. Thanks to @is-suzart (#193).

### Under the hood

- The plugin guide gains a design and quality standard for everyone writing third-party plugins, and a strict version for AI coding agents: a designed hierarchy, polish passes on real screenshots, bounded memory and idiomatic Rust.

## 0.33.0 — 2026-11-15

Install apps from any tar archive, tidy up the download afterwards, and skip the compile on NixOS.

### Improved

- The App Installer takes plain `.tar` and `.tar.bz2` archives, and recognises every archive by what it really is, so a download no longer needs renaming to `.tar.gz` first.
- Once an app is installed, the installer offers to move the file you installed it from to the Trash. Choose _Keep the file_ or _Move it to the Trash_ under Studio → Plugins → App installer → After installing to skip the question.
- NixOS can download Mandara prebuilt instead of compiling it. Turn on `programs.mandara.binaryCache.enable`, or accept the cache when `nix run` asks; it applies when your Nixpkgs matches a current NixOS channel.

## 0.32.1 — 2026-11-15

This update fixes session selection in Mandara Login.

### Fixed

- Clicking a session in Mandara Login now selects it.

## 0.32.0 — 2026-11-15

Third-party plugins can now become part of the desktop itself: rich native
views, Studio tabs, launcher results, commands and the desktop's services,
each behind a permission you grant and can take back.

### New

- Third-party plugins draw rich native views with text fields, switches, sliders, segmented controls, grids, virtual lists, images and charts, in your theme, light or dark, and in right-to-left languages.
- Plugins can add their own tabs to Studio's Themes, Bars, Desktop and Wallpaper pages, offer launcher results, size their own panels, and offer commands you can run with `mandara msg plugins run`, bind to shortcuts or use in hooks, skills and agents.
- Plugins can ask for what's playing, media controls, wallpapers, pictures in folders you choose, windows, workspaces, system load, the clipboard, notifications, on-screen displays, desktop events, timers, other plugins and one web address at a time. Each one is off until you switch it on in Studio → Plugins → the plugin → Permissions, and you can switch it off again at any moment.
- Every third-party plugin page and store card links to its source code and to where you can report an issue.
- The moon-phase example plugin is a full showcase: a rendered moon for every phase, a look-ahead slider, an illumination chart, coming full and new moons, a moon calendar tab in Studio → Desktop, `moon ` results in the launcher and a full-moon reminder.

### Under the hood

- Sensitive plugin actions (reading the clipboard, opening a page, setting a wallpaper, closing a window) only work right after you click or type in that plugin, plugin views, requests, queues and launcher time are bounded, and the compliance check now tries every new kind of plugin view.
- The plugin interface is now one contract (`mandara:plugin@0.2.0`) with a single `render` for every surface. Third-party plugins built for the earlier interface no longer load until their authors rebuild them against the updated guide.
- Two programs loading the same plugin at once can no longer crash on a half-written compiled-plugin cache.

## 0.31.0 — 2026-11-15

Matching login and lock designs, and room to work with compositor shortcuts.

### Improved

- Login and lock settings share one **Login & Lock Screens** page with separate tabs. Existing page links keep working.
- All six login designs are available on the lock screen, including Midnight card, Ghostline, Chrome Halo and Meridian. Each screen keeps its own selection.
- Compositor shortcuts fill the available space, with a separate value editor, clearer key chords and conflict hints. Clean selections switch directly; unsaved changes stay protected.

## 0.30.2 — 2026-11-14

Keep your own NixOS channel when adding Mandara.

### Fixed

- NixOS and Home Manager build Mandara with the host's packages. The install guide keeps your existing Nixpkgs input, kernel and driver configuration; standalone runs use the tested NixOS unstable channel.

## 0.30.1 — 2026-11-14

This update repairs MangoWM startup and improves compatibility with older
graphics hardware, and removes the empty frame around Studio Looks.

### Fixed

- MangoWM autostart now works when the compositor is using its system defaults without a user config. Setup keeps the defaults in a validated user copy, handles TOML and separate XDG directories, and reports missing startup connections instead of silently passing (#174).
- Older OpenGL GPUs can use the existing compatible renderer instead of being rejected for storage-buffer or compute features that the interface does not need (#174).
- Studio Looks keep their spacing inside the painted window instead of leaving a translucent rectangle around it. Dialogs stay clipped to the same frame.

### Under the hood

- Compositor status follows startup includes off the UI thread.
- Nix checks reserve more build headroom during optimized linking.

## 0.30.0 — 2026-11-14

Give Studio its own look, take control of app permissions and keep a way
back with backups and snapshots. Compositor shortcuts can be edited safely,
and more apps can follow your colours.

### New

- **Chat with your own AI server.** Local AI connects to Ollama, llama.cpp, Jan, LM Studio, AnythingLLM workspaces and compatible servers, with streaming replies, Stop, Copy and a chat that clears when closed. Existing Ollama memory controls remain available.
- **Keep a way back.** Backups brings encrypted backup history, restore-to-copy, native Btrfs snapshots and reviewed disk cleanup into one optional plugin.
- **See what each app can reach.** App permissions shows Flatpak sandbox grants and lets you change personal overrides with backups and Undo. Both new plugins ship switched off.
- **Give Studio a look of its own.** Themes → Studio brings nine window designs, from quiet glass and paper to cut corners and bold ink. Refine its sidebar, controls, colours and fonts independently; desktop Look changes leave it as you chose it.
- **Edit your compositor's shortcuts in Studio.** Keyboard shortcuts → Compositor finds the running compositor and its native bindings. Edit individual values, see clashes with Mandara's shortcuts, and save with backups, validation and Undo. Computed bindings stay read-only with a reason.

### Improved

- Local AI gets a quieter toolbar, a searchable model drawer, lighter conversation styling and one composer with clear Send and Stop states.

- The Nix flake defaults to stable NixOS and downloads Nixpkgs from the official channel archives. Stable, unstable and the older 25.11 configuration are checked separately.
- **Find Helium by name.** Its shared browser theme is searchable in Other apps. GTK colours also reach Celluloid and Rufin Flatpaks; Rufin follows them with its theme and accent set to System.
- **Quieter Studio windows.** The name appears once, traffic-light buttons sit closer together, and preset previews keep their own colours, controls and surface details. Window buttons respect the compositor's supported actions.

### Fixed

- Storage reviews stay visible until you choose Continue or Cancel. App permissions preserves spaces in folder names and explains disabled XDG folders; shortcut discovery follows variable-defined Sway includes and every mode that loads MangoWM's managed settings.
- Shortcut scans preserve repeated MangoWM includes, escaped Sway variables, nested quotes and numeric filename escapes. Snapshot paging stops at the last page, escaped folder names remain readable in App permissions, and Undo preserves files replaced by another editor.
- Backups keeps completed restore locations across tabs and unrelated disk jobs, refreshes snapshot lists after changes and handles checks and restores with older distribution packages. Cancelled cleanup previews stay dismissed, and revoked app permissions remain available to turn back on. Broad host, full-root and equivalent folder grants lock overlapping permission controls.
- Stash summoned by a drag or shake shows only its drop zone until something lands in it. Standalone shelves keep their usual controls, and long shelf-menu options wrap within their rows.
- Stopping Local AI keeps any partial reply without displaying a false error, including while it connects or waits for the model.
- Backup histories keep the newest entries across source groups, literal repository names stay excluded, and cleanup previews leave shared files untouched. Conditional app permissions stay locked together so switching one off cannot expose another route.
- Long labels and shortcuts in the desktop's circular menu now wrap or shorten inside the centre circle, with padding that also holds at smaller sizes and in Arabic.
- Restoring your Look puts plugins back in their original top and vertical bar groups, including Raml Tram's middle rail. Hidden groups no longer create duplicate placements.
- NixOS Updates checks the default configuration before offering a rebuild or changing flake inputs. Supported actions stay available, unavailable ones explain why, and rollback uses an existing generation without needing the original build configuration. Flatpak updates remain available independently.
- The keyboard-layout badge now shows Niri and Hyprland's current layout at startup and follows switches immediately, including on NixOS.
- Source builds on NixOS now include the compression library needed by the Rust dependencies. Thanks to Abdellah Azarfane for the report and workaround (#173).
- Large shortcut configurations respect the retained-memory budget, sparse includes keep their valid files, and unrelated Niri edits preserve native shortcut conflicts. Sway environment include lists, named Hyprland submaps and linked Lua drop-ins retain their native behavior.
- Container network mounts no longer prevent Backups from listing storage, and Snapshots waits for its first read before showing an empty list.
- Backup, app-permission, model-loading and Local AI chat commands wait for their real operation deadlines instead of giving up after fifteen seconds.
- Optional Niri includes and MangoWM TOML modes keep their native shortcut conflicts. Scan-limit messages follow your language. App permissions rechecks effective grants before saving, and backup tabs retry cancelled reads without leaving an empty review or an outdated permission warning.
- **Non-Latin shortcut keys no longer crash the editor.** Arabic and other Unicode keys can be inspected safely.
- **Shortcut edits stay with the selected binding.** Labwc lists the bindings it recognizes and preserves unsupported nested chains. Oversized or ambiguous configurations explain why editing is unavailable. Hyprland checks use the variables active at each binding. Included files and continued blocks keep their shortcuts.

### Under the hood

- Backup safety checks cover parallel operations as well as interrupted cleanup.
- Nix CI gives optimized linking bounded swap space and limits competing builders, preserving the same release optimization settings.
- Discarded panel hosts no longer keep close watchers alive. Shared backup and permission views release their data after the last visible panel closes.
- Keep native shortcut checks and release manifests clean on current Rust and FreeBSD builds. Lock and file-watch checks handle concurrent process launches and directory replacement reliably.

## 0.29.0 — 2026-11-13

More apps can follow your colours. Desktop changes stay put. Display
settings survive a new Look and a fresh start. More widget controls do
what they say.

### New

- **More apps can follow your colours.** Browse app-template catalogs in Studio → Themes → Other apps, install only what you need, or write your own template. Installed templates follow every Mandara palette offline, with light/dark colours, custom colours, setup commands, browser integration and KDE schemes. Setup commands are optional; errors and managed-file restoration are visible in Studio. (#123)

### Fixed

- Save retries keep pending changes across background reloads, and interrupted app-import cleanup keeps its recovery records until removal is saved.
- Display edits made during Apply stay in your draft. Browser font changes handle comments and quoted CSS values, and failed configuration syncs stay retryable.
- Minute-based desktop widgets keep updating when shown on their own. Display drafts preserve edits made by other apps, and identical monitors keep their separate settings.
- App-template entry controls work from the keyboard, native actions appear in the approval review, and browser font changes preserve surrounding CSS.
- Updated app imports preserve personal lines, and recovered changes are saved before their recovery records are cleared.
- Failed compositor rollback keeps the original check error and points to any recovery copy.
- App-theme read and undo failures keep their recovery records for retry, including restored symlinks.
- App-template controls and paging arrows follow right-to-left languages.
- App-style changes can recover after an interruption, and a queued browser request cannot turn styling back on after you switch it off.
- Saved display profiles keep their identity when renamed, and reconnecting a monitor on a reused port keeps each monitor’s own preferences. Failed saves and display reverts can be retried without losing undo history.

- **Desktop changes stay put.** Late saves from Studio no longer bring back removed widgets or discard unrelated edits. System-monitor titles, text alignment and visualizer appearance controls now reach their rendered layouts; controls that need a header explain why. Calendar and measurement-unit changes refresh cached widget layouts immediately, and an explicitly chosen font also reaches fixed digit and caption layouts. “No date” removes the full caption on mechanical clocks; the word clock explains its time-only layout.
- **Display settings survive a new Look and a fresh start.** Studio and shell commands share one Keep/Revert countdown, preserve unrelated display edits and remember kept arrangements independently of compositor keybind or layout management.
- **More widget controls do what they say.** Notes use your chosen text colour on paper sheets, dotted monitor gauges can also be wavy, and a continuous audio wave explains why its gap control is locked.

### Improved

- App templates show their file destinations and commands before you enable them, with a keyboard-accessible review list. Updates ask for another review, and sharing a browser palette with other apps requires your explicit approval.

- **A friendlier introduction to Mandara.** The README gets shorter, clearer copy while keeping every screenshot, feature list and gallery layout.

- **An easier Look picker on the website.** Search the collection or step through it beside the desktop preview, with the same colour swatches and live palettes. The website and guides now reflect all 19 bar presets and 86 built-in plugins, including Taskbar.

### Under the hood

- Compositor theming preserves edits and symlink changes made while its native checker runs.
- Hidden desktop widgets stop scheduling clock ticks, and cached widget paints avoid temporary settings and font copies.
- Build cleanup keeps libraries used by running tests and doctests, even after Cargo releases its build lock.

## 0.28.3 — 2026-11-12

Mandara runs smoothly in virtual machines with 3D acceleration.

### Fixed

- **Smooth in virtual machines.** In a virtual machine with 3D acceleration but no Vulkan (GNOME Boxes, for one), Mandara picked a Vulkan renderer that runs on the processor and every frame crawled. It now looks for a real graphics card on Vulkan and OpenGL first, and uses OpenGL there.

## 0.28.2 — 2026-11-12

Changing display scale keeps the shell running.

### Fixed

- **Changing display scale keeps the shell running.** Applying a scale such as 125% after 150% in Studio no longer closes Mandara when its display surfaces are replaced, including when the dock is off. The shell also stays running when every display is temporarily disconnected.

## 0.28.1 — 2026-11-12

Mandara OS now follows every release.

### Fixed

- **Sound themes play again.** Shell sounds and Studio's previews could play in complete silence when your mixer's "System sounds" level was muted, as many desktops leave it. Mandara's sounds now follow only their own switch and volume, and a sound that really can't play leaves a clear line in the log.
- **Sound theme cards keep everything inside.** Play buttons, badges, the level outline and long names no longer spill past a card at any window size; buttons wrap to a second line on narrow cards.
- **Boot look shows your splash.** The splash in use and the other splashes installed on your system now show their picture, "Your boot" shows the splash and menu you have now, and an installed splash applies without downloading it again. Theme cards got even picture sizes and clear Active and Installed badges.
- **Icon and cursor cards no longer flicker on hover.** The lift now moves only the card, not the spot your pointer is tested against, so a card stays raised smoothly instead of bouncing at its lower edge.

### Under the hood

- **Every release now builds Mandara OS.** When a new version is published, the Mandara OS image is rebuilt around it automatically.

## 0.28.0 — 2026-11-12

Six new motion presets with their own choreography:. Studio → Motion shows
every preset as a tile. Window animations for MangoWM, Niri and Hyprland
0.55+:. Dock animations you can choose:.

### New

- **Six new motion presets with their own choreography:** Corniche tide, Lighthouse sweep, Felucca drift, Magnetic, Mercury and Raindrop. Content can rise like a swell, sweep in row by row, drift in on a slant, snap into place, stretch like liquid metal or drop in with a bounce.
- **Studio → Motion shows every preset as a tile** with a line on how it feels; point at one to preview it. New Choreography controls (Entrance, Cascade, Liquid stretch, Parallax) shape how panels, sidebar cards, the launcher, notifications and on-screen displays come in. Reduced motion turns them off.
- **Window animations for MangoWM, Niri and Hyprland 0.55+:** pick Fade, Swell, Beam, Drift, Snap, Liquid or Drop and a speed on the Motion page. They're written only to Mandara's drop-in and checked by each compositor's own checker.
- **Dock animations you can choose:** launching apps bounce, pulse or send out ripples; apps asking for attention bounce, pulse or wiggle; open-app dots grow in and shrink away; icons dip when a window minimizes; icons grow in, shrink out and slide over when you add, remove or reorder them; and the dock slides, fades or zooms in and out. Pick each in Studio → Motion → Dock.
- **New wallpaper transitions drawn on the GPU:** Ripple, Tide, Tear, Glitch, Shatter and Dissolve, starting from the centre or the pointer, with their length set on the Motion and Wallpaper pages. They play on the default wallpaper too.
- **Sketch wallpaper transition:** the new wallpaper's outline is drawn first, its subject first when Mandara has a depth mask for it, then the image fills in with a fade, a watercolour bleed or a wipe along the strokes.
- **Presets carry their personality further:** the six new ones also set matching dock animations and wallpaper transitions (on by default), and window animations if you switch that on. `mandara msg motion presets` lists them and `mandara msg motion preset <id>` applies one.
- **Your own Looks.** Change anything after applying a Look and Mandara keeps it as a Look of your own ("Corniche Dusk · Custom", renamable), stored as just what you changed, so it follows improvements to the original. Save, rename, duplicate, delete, export and import Looks in Studio → Themes → Looks or with `mandara msg look …`. Look files are small, carry nothing personal and are checked strictly on import.
- **Thirteen new Looks**, one on every bar style, plus Redmond (a Windows 11-style taskbar desktop), Cupertino (a macOS-style menu bar and dock), Library Desk, Zen (a hidden pill with hot corners) and Ink Rush, a cel-shaded comic desktop set in the Bangers comic face (SIL Open Font License; Studio → Maintenance fetches it with Mandara's other fonts).
- **The Taskbar bar style:** your pinned and running apps centred next to the launcher, with a stacked clock and date, in Studio → Bars → Presets or `mandara msg bar style taskbar`.
- **Ink style:** ink outlines, hard shadows and halftone or hatched shading for the bar, panels, launcher, dock, notifications and cards (Studio → Themes → Fine-tune → Ink).
- **Speech-bubble notifications.** With the ink style, notifications can pop up as comic speech bubbles whose tail points to the notification corner; Ink Rush turns them on.
- **Comic burst** wallpapers in the wallpaper generator.
- **Sound themes.** Studio → Themes → Sounds installs, previews and applies desktop sound themes (freedesktop, Ocean, Oxygen, Ubuntu, elementary, COSMIC, Deepin, Materia, or your own folder, archive or link), for Mandara's own sounds and, with Apply to apps, GTK and KDE apps. Opt-in; `mandara msg sound …` scripts it.
- **More shell sounds:** locking and unlocking, drives plugged in or removed, emptying the Trash, brightness ticks and finished installs, each with its own switch. Do not disturb now quiets the ones that come unasked.
- **Stash**: floating shelves you drop anything onto (files, folders, pictures, text, links, any data) and drag back out into any app. Summon one by shaking the pointer over the desktop, bar, dock or a panel, with an edge catcher, the bar item, the tray, a keybind or `mandara msg stash new`. Shelves move to any display, resize, minimize to the bar or tray, and stay until you close them, even across restarts. Opt-in in Studio → Plugins.
- **Stash's edge catchers** are off by default and only allowed on an edge nothing else uses. Studio names what uses an edge, offers to turn it off or move it, and asks which one keeps an edge when something later wants it.
- **Boot look** (opt-in): restyle the boot menu (GRUB, Limine, rEFInd) and the boot splash (Plymouth) with popular themes or your own SVG or picture, in Studio → Themes → Boot or with `mandara msg boot …`. Every change shows its plan first, asks for approval, is backed up, is checked with the bootloader's own tools, and can be restored in one click.
- **Icon themes.** Studio → Themes → Icons offers fifty popular open-source icon sets. Each downloads only when you pick it and installs only if its checksum matches. Apply sets your launcher, dock and tray icons and your apps' icons in one go, and _Follow your desktop_ puts back what was there.
- **Install your own cursor and icon themes** from an archive, a folder or a link. A link has no known checksum, so Studio asks before downloading it, and nothing inside a theme is ever run.
- **Right-click the desktop for a ring menu.** Icons on chromatic glass bloom out around the pointer, and a glowing arc follows it. Add widget opens your widgets by shelf (clocks, music, system, productivity, weather and more), each with its own icon. Hold the right button and flick toward an item to pick it in one motion, even through the shelves, or use the arrow keys. Prefer the old list? Switch back in Studio → Desktop → Context menu.
- **Studio → Desktop → Context menu**: choose the ring or the classic list, which items show and in which order, add your own programs, and set the ring's size, labels, gesture, glass and animation, with a live preview.
- **labwc joins the supported compositors.** On labwc 0.8.3 and later, the bar's workspace pills show your workspaces and switch to one when you click it, and the window title, window list and displays follow labwc too, over standard Wayland protocols without ever making the bar wait. labwc keeps its settings in `~/.config/labwc`, so Mandara writes nothing there: add `mandara &` to `~/.config/labwc/autostart` to start it with labwc. labwc doesn't say which workspace a window is on, so the pills can't show which ones have windows, and the layout pill can't change labwc layouts.
- **COSMIC joins the supported compositors.** In a COSMIC session the bar shows each display's workspaces, switches to one when you click it, marks the ones with windows and can move a window to another workspace, and the dock and window switcher list COSMIC's windows too. COSMIC keeps its settings in COSMIC Settings, so Mandara writes nothing there: add `mandara` in COSMIC Settings → Applications → Startup applications, and switch COSMIC's dock off there if you only want Mandara's.

### Improved

- **Studio shows previews of Looks and themes by default**, and draws each Look's preview only while it's on screen.
- **Ink outlines stay strong in dark mode**: a light ink over a dark hard shadow.
- **Cursors and Icons get their own tabs on Themes.** While a plugin is off, its tab shows what it does and one button to turn it on. The cursor gallery gains search, a Dark / Light filter, cards that lift under the pointer, a busy cursor that animates while you hover, and your installed themes as cards.
- **Side bars and the sidebar are set up in one Sidebars tab.** Studio → Bars no longer has two look-alike tabs: Sidebars shows what each screen edge holds (nothing, a side bar, which is a slim bar of items, or the sidebar, the panel that slides out with tabs and cards) with small previews, and below it only the settings for what you picked. An edge never ends up with both, the sidebar moves when you give it the other edge, and the rail that Expressive and Raml Tram join to the bar points you to its preset. Old links such as `mandara studio bars/side-bars` and `bars/sidebar` still lead there, and sections you opened or closed stay that way.
- **Studio's Desktop widgets page is now Desktop**, with Widgets, Cards & visualizers and Context menu tabs. Old links still open it.
- **Counts on bar items sit neatly on round buttons and rails.** Unread notifications, updates and crash reports no longer spill off the item, keep a steady width, and read 99+ past 99 instead of a stuck 99.

### Fixed

- **The dock's attention bounce keeps calling in bursts** instead of stopping after the first, and a launch animation ends on time even when the app never opens a window.
- **Changing a bar preset or a Look no longer removes your desktop widgets or the bar items you added.** Your widgets keep their places and settings, your items stay where you put them, the plugins they need stay on, and _Restore my look_ keeps what you added while a Look was on.
- **Expressive and Raml Tram show the workspaces once, down their rail.** Picking them while keeping your items no longer leaves the workspaces (or the screenshot button) on the bar as well, and setups that already picked them are tidied up on update.
- **The launcher in Expressive and Raml Tram sits in the corner where the bar meets the rail**, centred, at every bar size and edge, and Studio's preset cards show it there.
- **System monitor brings its stat blocks, meters and rates, and switches their plugins on**, even when you keep your items, from Studio or `mandara msg bar style system-monitor`; picking another preset takes them away again.
- **The window list no longer keeps a CPU core busy after its connection closes.** When the compositor went away or the window service shut down, the background thread behind the dock and window switcher could spin at full speed; it now stops.

## 0.27.0 — 2026-11-11

Aqueous joins the supported compositors (#162). The password dialog no
longer freezes, and asks once instead of twice. Changing a display's scale
no longer makes the top bar disappear.

### New

- **Aqueous joins the supported compositors (#162).** On Aqueous the bar's workspace pills now show each display's workspaces and switch to one when you click it, and the window title, displays, keyboard layout, window moves and the Overview hot corner follow Aqueous too, all over its own IPC socket without ever making the bar wait. Aqueous keeps its settings in its own files, so Mandara writes nothing there; the layout pill can't change Aqueous layouts, because Aqueous has no command for that yet.

### Fixed

- **The password dialog no longer freezes, and asks once instead of twice.** When two requests came back to back (Studio refreshing its admin helper, then applying your login screen, or the update manager doing the same before updating), the second dialog lost the question polkit had already asked and waited forever, so your password went nowhere until you cancelled and tried again. A request that arrives while the previous dialog is still closing now keeps its prompt, and refreshing the admin helper happens in the same approval as the action itself. A system update on Arch with AUR packages still asks a second time for the AUR step, because that one goes through `sudo`.
- **Changing a display's scale no longer makes the top bar disappear.** Going between fractional scales (for example from 1.5 to 1.75) never resized the shell, so the bar ended up above the top of the screen. The shell now follows each screen's scale, and the wallpaper fills the screen again after you lower it.

## 0.26.1 — 2026-11-11

Applying a login screen from Studio no longer fails with "unknown variant
`logo`".

### Fixed

- **Applying a login screen from Studio no longer fails with "unknown variant `logo`".** Updating Mandara replaces your own copy without a password, but the root-owned copies it runs as an administrator stayed on the version they were first installed with, and an old one couldn't read the newer config. Studio now refreshes its admin helper when it's older than the Mandara you run (one extra approval, once per update), and applying the login screen also brings the login screen's own copy up to date, so the screen you see at boot reads what you designed.

## 0.26.0 — 2026-11-10

Mandara Login has three new looks that move the sign-in off the middle of
the screen: Ghostline, Chrome Halo and Meridian. The Productive bar is a
work desk of its own, on a portrait screen the login screen is no longer
drawn oversized, and the website is readable in every colour and never
wider than your phone.

### New

- **Three new login screen looks: Ghostline, Chrome Halo and Meridian.** Studio → Login screen → Looks now has six designs, three to a row, each with a small picture of where things sit. **Ghostline** puts the sign-in on the left in a bracketed wireframe panel on graphite, with live readouts (keyboard layout, uptime, time zone), a terminal password line that fills one cell per key, and a thin clock beside a ruler of the day on the right. **Chrome Halo** sets a light clock inside a slowly turning ring of iridescent light that brightens as you type, with a machined two-layer sign-in module and a pill button on the right. **Meridian** has no boxes at all: your name and password sit on one fine line across a calm dawn field, over enormous faint numerals, in light or dark. Every piece is also a setting you can mix into any look: clock faces, card styles, the terminal and recessed fields, the pill button, the HUD, prism and horizon overlays, and _Light colours_. All three work on FreeBSD too, and `mandara greeter --demo --look ghostline` (or `chrome-halo`, `meridian`, with `--scheme light` or `dark`) previews them.

### Improved

- **The Productive bar preset has a look of its own.** It used to be the Glass pills bar with a few items swapped. Now it's a work desk along the bottom edge: the focus timer and the window you're in sit in the middle, your to-dos and notes on the left, system load and the clock on the right, each group on a soft capsule of its own. Its card in Studio → Bars → Presets draws exactly that, and picking another preset afterwards takes the capsules away again.

### Fixed

- **The website is readable in every colour and never wider than your phone.** Every piece of text now meets the WCAG AA contrast minimum in light and dark, in all seven Looks: the notification caption, the FreeBSD and immutable-system cards' lists, links and label, the right-to-left language labels and the typed agent line, which disappeared completely in Pharos Ink. The design and its decorations are unchanged. On a phone the page stays exactly as wide as the screen: the turning shapes in the hero and the shortcut search box no longer push it sideways, at any width from 320 px up.
- **The login screen fits portrait screens.** On a screen turned upright, Mandara Login sized everything by the screen's height and drew it far too large. It now sizes by the shorter side, so a portrait screen looks like the same screen turned landscape.

## 0.25.1 — 2026-11-10

On FreeBSD, the login screen's power buttons no longer need the `operator`
group, which could read your disks. The website looks right on phones
again, and the text on the AI Shell Agent card no longer jitters.

### Fixed

- **The login screen on FreeBSD no longer needs the `operator` group, which could read your disks.** Mandara Login's Sleep, Restart and Shut Down buttons now go through ConsoleKit2 with one small polkit rule that lets the login screen's user do exactly those three things and nothing else. The next `mandara install` writes it and takes that user back out of `operator`, where 0.24 and 0.25 had put it, and tells you it did. The first press after boot no longer leaves the login screen waiting forever, and `mandara greeter power-rule` shows or undoes the rule.
- **The website fits phones again.** Its top bar is two tidy rows on a phone: the name with the Discord, Ko-fi and GitHub buttons, then the page links beside a small light / dark switch. The text on the AI Shell Agent card (and the NixOS, FreeBSD and immutable cards) no longer jitters while the shape behind it turns.

## 0.25.0 — 2026-11-10

Mandara runs on FreeBSD: every release now has a FreeBSD build, with its
system readings, updates and installer. On Arch, _Update all_ updates your
AUR packages inside Mandara too. The System monitor widget shows NVIDIA and
AMD GPUs, files in the dock's Downloads open with your default app, and
the Trash opens in your file manager.

### New

- **Three new bar presets: Stanley Bridge, Pharos Beam and Raml Tram.** Studio → Bars → Presets has three more one-click bars named after Alexandria. **Stanley Bridge** splits the tile dock into three floating docks of squircle buttons that span the bottom like a bridge's arches. **Pharos Beam** hangs a narrow lantern of tonal tiles and scalloped accent buttons from the top edge. **Raml Tram** runs one line of flower stops along the top and down the left edge, a top bar joined to a rail. Each has its own little drawing on its card, everything in it stays adjustable afterwards, and picking another preset puts back exactly what it set. `mandara msg bar style stanley-bridge` (or `pharos-beam`, `raml-tram`) applies one from the terminal.
- **System monitor is a monitoring bar now, not Classic with other items.** The preset became a style of its own: a slim status line along the bottom edge where every reading sits on a square-cornered stat block, CPU and memory meters and network rates up front in the middle, in your monospace font. Its card shows a little strip of bar graphs, so it no longer looks like Classic's. `mandara msg bar style system-monitor` applies it.
- **App icons in the workspace buttons of every bar style.** The styled bars ignored _App icons_ (Studio → Plugins → Workspaces): tags showed the plain pills, and on a rail only numbers. Now every style draws each tag as a button in its own shapes (a flower on Rail and Raml Tram, a cookie or circle on Expressive, a squircle on Tile dock, a burst on Pharos Beam, connected tiles on Segmented) with the icon of the app on it, the tag you're on in the accent and empty ones showing their number. Turning _App icons_ off shows numbers only, as on the classic bar.
- **Your AUR packages update in Mandara too.** On Arch, _Update all_ now runs pacman, then your AUR helper, then Flatpak, all in the Updates panel's one progress card instead of opening a terminal, and the AUR's own _Update_ button updates just the AUR. Mandara uses the AUR helper you have (paru first, then yay, pikaur, Aura, trizen or CachyOS's Shelly), or the one you pick under Studio → Plugins → Updates → _AUR helper_. The helper always runs as you, never as root, and when it installs what it built, its sudo asks for your password in Mandara's own password dialog (once more after the system step, since sudo can't reuse that approval; the dialog says so). The card shows which package is downloading, building or installing, _Cancel_ stops a build, and a package that doesn't build is named with the reason, with _Open in terminal_ when it needs you.
- **`mandara install` on FreeBSD.** The installer recognises FreeBSD (and GhostBSD), installs everything from FreeBSD's own packages with pkg, turns on D-Bus and seatd in rc.conf and starts them, adds you to seatd's group so a compositor can open the seat, sets up the admin helper the FreeBSD way, and can install Niri, Hyprland, Sway or River Classic for you. What FreeBSD doesn't have (NetworkManager, BlueZ, monitor brightness over DDC/CI) is skipped with a short note instead of an error.
- **Your system at a glance on FreeBSD.** The process hunter, Resources, mini stats, the desktop system monitor and Studio's Performance page read FreeBSD's own counters, so CPU, memory, swap, load, uptime, temperatures (with coretemp or amdtemp loaded), drives and network traffic all show real numbers. Batteries come from UPower or straight from ACPI, brightness from FreeBSD's backlight devices, and the volume keys and sound panel drive FreeBSD's own sound system when neither PulseAudio nor PipeWire runs.
- **Network and power on FreeBSD.** The network panel shows your wired and Wi-Fi links from ifconfig and wpa_supplicant, updates the moment a link changes, and joins Wi-Fi networks without your passphrase ever showing up in a process list. Lock, sleep, restart and shut down go through ConsoleKit2, or through FreeBSD's own `shutdown` and `acpiconf` behind Mandara's password dialog. What FreeBSD can't do (Bluetooth, power profiles, hibernation, hotspots, and the plugins that manage systemd, coredumps, Linux sockets and Linux apps) is locked in Studio with a sentence saying why.
- **Mandara Login on FreeBSD.** Once greetd is built (it isn't packaged for FreeBSD yet; the guide shows how), `mandara greeter use mandara` switches login screens through rc.conf, reads greetd's config from `/usr/local/etc/greetd`, and _Unlock keyrings at login_ writes PAM lines FreeBSD understands. Mandara's password dialog works with FreeBSD's polkit and ConsoleKit2 sessions too.
- **Mandara runs on FreeBSD.** Every release now comes with a FreeBSD build for FreeBSD 14.4 and newer on amd64, signed and checked like the Linux ones. The one-line install recognises FreeBSD, downloads that build (with FreeBSD's own `fetch` when curl isn't installed) and hands over to `mandara install`, and Studio → About → _Update now_ keeps it current with small patches, just as on Linux. See the FreeBSD section of the install guide for the packages it uses and the compositors that run it.
- **The main menu in your bar's gaps.** On glass pills, the island, the micro pill, the notch and the _Segmented_ and _Tile dock_ styles, the space between the pieces belongs to the desktop, so a right-click there opened the desktop's menu. Turn on _Main menu in the bar's gaps_ (Studio → Bars → Bar → Behaviour) and a right-click anywhere in the bar's strip opens the main menu instead. The desktop's menu is still a right-click anywhere else on the desktop, or one tile away on the main menu's Apps & tools page (_Desktop menu_). Off by default; full-width and side bars have no gaps, so Studio says so there.
- **A main menu rail as tall as the menu.** _Rail height_ (Studio → Bars → Drop-down panels → Main menu) can stretch the main menu's rail to the height of the panel beside it. Its buttons spread out evenly from top to bottom, with equal gaps and the divider halfway between the pages and the shortcuts, and a mashrabiya lattice in the tiles' accent rises from the rail's foot and fades out on its way up, in every tile style, light and dark, and right to left. The rail still hugs its buttons by default.
- **Mandara installs on image-based systems.** On Bazzite, Silverblue, Kinoite, Bluefin, Aurora and the other Fedora Atomic images, on openSUSE Aeon, Kalpa and MicroOS, and on Vanilla OS, the same one-line install now puts Mandara in your home folder and adds only the system packages your image is missing, checked one by one so nothing it already ships is layered again. Everything that needs no reboot is set up right away; then, after one question, the missing packages go into your next image in one `rpm-ostree`, `transactional-update` or `abroot` step, and the installer tells you to restart. Mandara Login's greetd and cage come in the same step, and after the reboot it's one click away in Studio → Login screen. On SteamOS, whose system can't keep packages, Mandara installs into your home folder and tells you what it couldn't add. The Updates panel agrees: on these systems it shows your Flatpak updates and leaves the system itself to its own tool.
- **System updates on FreeBSD.** The Updates panel counts your package updates with pkg, and _Update all_ updates the whole system right in the panel, behind Mandara's own password dialog. On a traditional base system it updates your packages with pkg, then your release's security and errata patches with freebsd-update. On a base system installed from packages (FreeBSD 15's VM and cloud images, or its installer's _Packages_ choice) the panel counts the base system's updates too, and pkg updates it alongside everything else, never freebsd-update. Everything downloads first (and can be cancelled until then), then installs, with the same live phases, counts and log as elsewhere; a new kernel or kernel module suggests a restart, and a -STABLE system or a release past its end of life gets its packages updated with a clear warning about the base system.
- **Mandara runs on FreeBSD.** Every release now comes with a FreeBSD build for FreeBSD 14+ on amd64 (14.4 and newer, FreeBSD 15 included), signed and checked like the Linux ones. The one-line install recognises FreeBSD, downloads that build (with FreeBSD's own `fetch` when curl isn't installed) and hands over to `mandara install`, and Studio → About → _Update now_ keeps it current with small patches, just as on Linux. See the FreeBSD section of the install guide for the packages it uses and the compositors that run it.

### Improved

- **Preset cards look like their bars.** The plain bar presets' cards now draw a dot for each item in each group, so a busy bar looks busy and Classic and Minimal no longer share one picture.
- **Fresh login and lock screen pictures.** The README and the lock and login guides now show Mandara Login in all three of its designs (Mandara with its emblem, Midnight card and Material You), the lock screen in its Mandara and Material You designs, and Studio's Login screen page with its three looks.
- **The System monitor desktop widget shows your NVIDIA GPU, and every reading is yours to pick.** The widget now reads its GPUs from the same place as the Resources panel, so NVIDIA cards (through `nvidia-smi`) show up next to AMD and Intel ones, with load, video memory, temperature and power draw, one line per GPU when you have several. Two new readings join the rest, **VRAM** and **Swap**, off until you switch them on. Pick what the widget shows in Studio → Desktop widgets → _Readings_, or right-click the widget in _Edit desktop_ and choose _Readings_ to tick them right there. A GPU reading your machine can't show is locked with the reason (no graphics card, `nvidia-smi` missing, or a card that doesn't report it), and the widget leaves it out instead of showing an empty row. Existing widgets look exactly as before.
- **Discord and Ko-fi in the website's top bar.** Join the community or support Mandara right from the floating bar, next to GitHub, in the page's own colours.
- **FreeBSD and immutable systems on the website.** The install section gets a FreeBSD card and an "Immutable? No problem!" card beside NixOS, each with how to install there. The "Ask in your words" card types its example without moving the text around it, and the bar styles' preview sits centred beside its list.
- **Mandara in motion, right on the homepage.** The website's first screen now plays a 40-second film: Looks recolouring the whole desktop in one click, the four bar styles, the launcher, panels springing open, live widgets, Studio changing colours as you watch, the Material You lock screen, and a nod to FreeBSD. It loops quietly with the sound off, _Sound on_ plays its original soundtrack, and it loads only after the rest of the page.
- **The `!` shell agent uses far less memory and answers sooner.** Its compilers now read their weights straight from the model file instead of copying them into memory, and Qwen keeps its word table compressed. In our tests a Qwen request's private memory fell from about 1.6 GiB to under 700 MiB and FunctionGemma's from about 570 MiB to about 470 MiB, and an English request with Qwen shows its candidates in about a fifth of a second instead of over a second, because Qwen now loads after the search. The previews are the same as before.
- **A closed sidebar uses no memory for its cards.** Sudoku, 2048, Radio, Feeds, Reddit and every other sidebar card are now made when the sidebar opens and let go a moment after it closes: their views, rows, posts, pictures, timers and connections go, a game is saved and put away, a third-party plugin shown only in the sidebar is unloaded, and the memory goes back to the system. Before, every card was built at startup, even with the sidebar never opened, and stayed for good. Opening the sidebar is as quick as before, a quick close and reopen keeps the cards as they were, and anything you were in the middle of comes back: a half-typed task or list name in To-do, and in Notes the note you had open (in its editor, at the same spot), your search and a topic name you were typing.

### Fixed

- **Files in the dock's Downloads open again.** Clicking a file in a stack's fan did nothing: pressing on any file but the one next to the dock closed the fan before the click finished, and the files that did get through went to the desktop portal, which shows its own app chooser for files instead of using your default app and never said when that failed. Every file in the fan now takes the click, and files open straight in the app you picked for their type in Studio → Applications → Defaults, then your system's defaults (a type without an app of its own uses its parent's, so a `.log` opens in your text editor). Folders open in your file manager. If no app opens a file, or the app can't start, a notification says so and where to pick one.
- **The Trash opens in your file manager.** Opening the Trash from the dock handed `trash:///` to whatever claims that address. It now opens in your own file manager (the one in Studio → Applications, or your default for folders): Nautilus, Nemo, Caja, Thunar, PCManFM and PCManFM-Qt get `trash:///`, Dolphin gets `trash:/`, and COSMIC Files and any other manager get the Trash folder itself (`~/.local/share/Trash/files`, created if it's missing). A desktop widget that opens `trash:///` does the same.
- **The login screen preview keeps its buttons apart.** In `mandara greeter --demo`, the Midnight card's colour scheme switcher no longer sits on top of _Exit demo_: anything in a top corner moves just below the preview's buttons, in right-to-left languages too. The real login screen keeps the switcher where it was.
- **The Feeds and Reddit sidebar cards show up.** Both plugins came with a sidebar card, but Studio's _Add a widget_ list, the _Add to sidebar_ button on their plugin pages and `mandara msg sidebar tab widget add` didn't offer them, so you couldn't put them on a tab. They're there now, next to the Radio, Sudoku and 2048 cards, and a check keeps every future card on that list. The Reddit card also shows a _Find communities_ button when you follow no community, instead of nothing at all.
- **Login screen backups only root can touch.** `mandara greeter use` kept its backups inside the login screen user's own folder, so that user could swap in a backup that `sudo mandara greeter restore` would then carry out. Backups now go to `/var/lib/mandara-greeter-backups`, which only root can change, and a restore runs only the service commands its switch could have made, for that switch's own login managers. Backups made by older releases still restore when root owns them and nobody else can change them.

### Under the hood

- **Mandara compiles for FreeBSD.** The whole workspace, its tests included, now builds for FreeBSD 14 (amd64) without a single warning, and the FreeBSD check in CI is a required one: a change that breaks the FreeBSD build can't land. The bar, panels and Studio use the same Wayland layer surfaces there as on Linux.
- **Mandara compiles for FreeBSD.** The whole workspace, its tests included, now builds for FreeBSD 14 and 15 (amd64) without a single warning, and the FreeBSD check in CI is a required one: a change that breaks the FreeBSD build can't land. The bar, panels and Studio use the same Wayland layer surfaces there as on Linux.

## 0.24.0 — 2026-11-09

Update your whole system right from the Updates panel. Pick how every
control looks, or set them all at once with a preset. Mandara Login and the
lock screen get a Material You design, the power menu can float as cards in
the middle of the screen, and four bar styles look nothing like the usual
strip. The Mandara emblem shows on the login screen again.

### New

- **Update your whole system from the Updates panel.** _Update all_ now installs your updates right in the panel instead of opening a terminal: Mandara runs your distribution's own package manager (pacman, APT, DNF, Zypper, XBPS or apk) and asks for your password with its own dialog, then updates your Flatpak apps. You see each phase as it happens (refreshing, downloading 3/46, installing 12/46, running hooks) with a progress bar and the latest log lines, you can cancel while it's still downloading, and the update keeps going if you close the panel. When it's done you get a clear summary, a gentle "restart to finish" when the kernel or another core package changed, and plain explanations when something needs you (another program using the package manager, no network, a conflict, a full disk). Nothing is ever forced, and the AUR, image-based systems and the new _Run updates → In a terminal_ setting still use your terminal.
- **NixOS generations in the Updates panel.** On NixOS the panel now lists your system generations (date, NixOS version, kernel, which one is running and which one booted) and your home-manager generations. Update your flake inputs or channels and rebuild with _Switch_, _Next boot_, _Test_ or _Build only_ while the build's own progress fills the bar, see which inputs changed, roll back or switch to any generation after a confirmation, compare a generation with the running one (changed packages and closure size), and clean up old generations, keeping the running and booted ones.
- **A Material You design for the login and lock screens.** Studio → Login screen → Looks has a third look next to Mandara and Midnight card, and Studio → Lock appearance has a new **Design** choice with it. Its colours come from your wallpaper (Material's tonal scheme from the picture behind, cross-fading when another person's wallpaper takes over); the clock is big and stacked, hours in a tone of your accent, and its variable weight grows from thin as the screen wakes; your picture sits in Material's scalloped twelve-sided shape, which turns a little with each key you press and morphs into a circle while your password is checked. The password field is Material's filled field (the hint floats up as you type, the line under it turns your accent or red), with a round button beside it that squares off while held, and the sessions and other people are Material chips and menus, with tonal power buttons. The shape password symbols, right-to-left languages and reduced motion all work as before. Every part stays editable in the Login screen's other tabs (new choices: _Hours over minutes_, _Hours in the accent colour_, _Weight while idle_, a _Scalloped_ avatar, _Chips_ for other users, a _Filled_ field, a _Chip_ session picker, _Tonal_ power buttons, _Emblem in the accent colour_ and _Colours from the wallpaper_), and the Mandara and Midnight card designs look exactly as they did.
- **Pick how your buttons, toggles, fields, chips, meters and cards look.** Studio → Themes has a new **Components** tab, next to _Colors & style_, for every control the shell and Studio draw. **Buttons** can be _Square_, _Expressive_ (round at rest, the corners square off while you press and spring back), _Cut_ (corners cut at an angle) or _Elevated_ (a soft shadow that lifts on hover); **toggles** can be _Material_ (an outlined switch whose thumb grows and shows a check), _Expressive_ (the thumb stretches as it slides, check boxes round into circles as they fill, radio dots spring in) or _Round_; **text fields and search boxes** can be _Filled_, _Outlined_ (the hint floats up into a gap in the outline as you type) or _Pill_; **chips and choices** can be _Material_ (an outlined group with fine dividers) or _Connected_ (separate buttons that round fully when chosen); **meters, progress bars and rings** can be _Material_ (a gap and a stop dot), _Wavy_ or _Segmented_, always in the same space as before; and **cards** get _Asymmetric_, _Square_, smooth _Squircle_ or _Cut_ corners and a _Raised_ or _Outlined_ style. The designs apply everywhere at once: panels, the sidebar, the main menu, the bar's resource rings and layout pill, notification actions, the volume and brightness OSD, the launcher's search field and chips, tray menus, the installer and Studio itself, which follows a change the moment you make it. Every design is drawn as a real preview of the control on cards of one size, and five **presets** at the top (Classic, Material You, Expressive, Minimal and Brutalist soft) set every component in one click, leaving your corner size, shadows, panel edges and slider handle alone. Nothing changes until you pick something: every component keeps its classic look by default, right-to-left languages are mirrored, and reduced motion turns the springs off.
- **Looks bring their own components.** Each of the six Looks now comes with fitting component designs (Pharos Ink with _Minimal_, Night Frame with _Brutalist soft_, Anfushi Wave and Montaza Crimson with _Expressive_, Qaitbay Forest with _Material You_, Corniche Dusk with the classic ones), shown on the Look as a small badge. Picking a Look applies them along with the rest of the Look; a design you choose afterwards stays yours until you pick a Look or preset again, and _Keep my component designs when changing looks_ under Themes → Components keeps your own designs whatever Look you pick. Restore my look brings your designs back too.
- **Read Reddit in a panel.** The new Reddit plugin (Studio → Plugins, off until you switch it on) shows your communities, their posts and whole comment threads right from the bar: hot, new, top rated or rising, search within a community, galleries and pictures sized for the panel, comments you can fold and expand, more replies loaded in place, and a button to open a post in your browser or copy its link. Discover has a starter list of communities by topic, and you add, remove and reorder yours there. NSFW posts stay hidden and spoilers covered unless you choose otherwise, and nothing refreshes while the panel is closed. It works right away in a clearly labelled limited mode on Reddit's public feeds (one request a minute, no scores or reply threads); add a free "installed app" you create once on Reddit for full mode, and the panel walks you through it. Its token never leaves memory and renews by itself. Pick cards, compact rows or a picture-first grid from the panel's header, and add a sidebar card with a community's top posts. Type `reddit`, `subreddit` or `r/linux` in the launcher to get there.
- **Radio.** A new opt-in plugin plays internet radio: about seventy hand-checked stations on shelves for news, talk, pop, rock, jazz, classical, electronic, lo-fi, ambient, world music, Arabic, Qur'an recitation and kids, plus any station you add by its address (Mandara listens for a moment first to make sure it plays). The panel has a large now-playing card with the song title, live badge, format and buffer health, favourites you can reorder, search, a sleep timer that fades out and volume per station; the bar shows the station's art and a scrolling title, and a compact sidebar card (now playing, favourite, previous / play / next and volume) goes on any sidebar tab. Media keys, the media panel and the lock screen follow it, a dropped stream reconnects by itself, and you can search the radio-browser.info directory once you switch it on. Nothing runs until you press play. Turn it on in Studio → Plugins → Radio.
- **Sudoku and 2048, in the bar and right on your desktop.** Two new games, off until you switch them on in Studio → Plugins (or type "sudoku", "2048" or "games" in the launcher and pick _Turn on_). Play them in the bar's drop-down panel, as a card in the sidebar, or add them as a desktop widget and play right there: click the board to give it the keyboard, click anywhere else to give it back. One game is shared between the panel, the sidebar and the desktop and kept when you close it, restart the shell or log out, along with your best times and scores.
- **Sudoku** deals puzzles with exactly one solution at four levels (Easy, Medium, Hard and Expert), with pencil marks, highlights for the selected cell's row, column, box and digit, red conflicts, undo and redo, counted hints and mistakes, and a timer that only runs while the game is in sight. Play with the arrows and number keys (N for notes, H for a hint), the mouse or touch; a solved board gets a little wave of light (none with reduced motion).
- **2048** slides its tiles on the shell's springs and pops them as they merge, with a 4 × 4 board or a 3 × 3, 5 × 5 or 6 × 6 one, your score and best score, one step of undo, and the choice to keep going past 2048. Use the arrows or WASD, drag with the mouse or swipe with a finger. Studio → Plugins has each game's settings (level, highlights, timer, animations, undo, board size and accent colour), and Studio → Desktop widgets its width and style (Glass, Solid or Minimal). `mandara msg sudoku` and `mandara msg 2048` play them from a script.
- **A power menu made of cards.** Studio → Power & idle → Session menu → Style has a new **Cards** choice: lock, log out, sleep, restart, shut down and your other entries each float as their own card in the middle of the screen over the dimmed desktop, with the icon on a soft plate and the name underneath. Pick **Card layout → Row** to line them up side by side (wrapping onto a second row when there are many) or **Column** to stack them (wrapping into more columns). The cards pop in one after another, follow your card corners and style from Themes → Components, and work with the arrow keys (which move the way they point, also in right-to-left languages), Tab, Home and End, the number keys, Enter and Esc. Hold to confirm and the entry selected on open work as before, with the mouse, the keyboard or a finger on a touchscreen. Reduced motion shows them all at once, and small screens shrink the cards so they always fit.
- **Four bar styles that look nothing like the usual strip.** Studio → Bars → Presets has four new styles. **Expressive** is a tall bottom bar inside a thin frame round the whole screen, joined to a rail on the left: your tools sit on round accent buttons, widgets like the weather and the track playing on soft tonal tiles, and the launcher, clock, workspaces, sound, network and Bluetooth run down the rail on scalloped cookie badges. **Tile dock** is one floating island of large squircle tiles at the bottom, **Rail** a wide left rail of flower-shaped buttons in a screen frame, and **Segmented** drops the bar altogether for rows of connected tiles under the top edge. Each is made of settings you can keep tuning under Bars → Capsules and Spacing: items as capsules, tiles, squircles or connected groups, icon items as circles or Material 3 Expressive cookies, clovers, flowers and bursts in the accent or tertiary tone, how far items sit from the bar's edges, and a screen frame that now works round a top or bottom bar too. Panels still pour out of the new bars and morph back into their button. Picking any other preset or a Look puts back everything a style changed, and `mandara msg bar style expressive` (or `tile-dock`, `rail`, `segmented`, `none`) does the same from a script.
- **Side bars take the bar styles too.** Each side bar can now have a look of its own: pick _Expressive_, _Tile dock_, _Rail_ or _Segmented_ above its groups in Studio → Bars → Side bars, or with `mandara msg side-bar style right tile-dock`, and only that bar changes, so a rail of squircle tiles can sit beside a bar of connected groups. Its item style, item shape, icon shape, icon colour and inset can also be set on their own, each falling back to the shared side bar look when unset. _Shared_ (or `none`) puts back exactly what a style changed, and a side bar you shaped by hand is never touched.

### Improved

- **Feeds is a real news reader now.** The panel opens as two panes: a sidebar with all your articles, the ones you saved, your folders and every feed with its unread count, and one timeline of article cards with the feed's icon and colour, how long ago each came out, an unread dot, a short excerpt and its thumbnail. Search and an **All | Unread** filter narrow it down, and the keyboard works throughout. Open an article to read a clean copy right in the panel (no scripts, frames or trackers; pictures inside articles only when you allow them), save it for later, mark it read or unread, copy its link or open it in your browser. The bar shows your unread count as a badge, a number or a dot.
- **Feeds in the sidebar.** A new Feeds card for the sidebar lists your newest unread articles, from every feed or one folder you choose, with each feed's colour, how long ago it came out and an unread dot. Click one to read it in the Feeds panel. The card uses what Feeds already fetched, so it never downloads anything on its own.
- **Adding feeds is easy.** In Studio → Plugins → Feeds → Settings, type a site's address and Mandara finds its feed for you; rename feeds, file them into folders, give them colours, reorder or remove them, import and export OPML from other readers, or pick from 26 starter feeds by topic, each checked to work today. In the launcher, searching "rss", "news" or "feeds" finds Feeds and its actions, and typing a web address offers **Subscribe in Feeds**.
- **Feeds that just work.** RSS 1.0 and 2.0, Atom and JSON Feed all read the same way, including feeds with odd encodings, stray text before the XML, HTML entities, missing or impossible dates and relative links. Downloads are compressed, follow safe redirects and remember when a feed moved; a feed that fails waits longer before trying again instead of hammering its server, and its last articles stay readable. Nothing downloads while nothing shows your feeds, unless you turn on the new background refresh (at most every 15 minutes), with optional, rate-limited notifications for new articles. Your existing feed list and read history carry over.
- **A new website.** Mandara's homepage is redesigned in the shell's own Material You language: expressive shapes, tonal surfaces and Alexandria type that breathes from hairline to black. Every screenshot now comes in a light and a dark version and follows your colour scheme, and an Auto / Light / Dark switch sits in the floating top bar. Pick a Look and the whole page takes on its palette. See the built-in surfaces side by side, flip through the four new bar styles, drag a slider through all five Studio designs, search every default shortcut, and browse the seven compositors and all 81 plugins. It works without JavaScript, follows reduced motion, and has a place ready for a short film of Mandara in motion.

### Fixed

- **Cut and squircle cards keep their corners.** With Themes → Components set to Cut or Squircle corners, cards in panels, the sidebar and Studio came out slightly rounded, because the clip that keeps their pictures and hover fills inside also trimmed the card's own outline. The outline now draws past that clip, so cut corners stay cut and squircles stay squircles, while the content inside is still clipped to them.
- **Live streams say "Live".** Internet radio and other live streams no longer show a running time and an empty progress line in the media panel, the sidebar, the now-playing card and the desktop media widget. They show "Live" instead, and nothing ticks every second while one plays.
- **Panels close in one smooth motion.** A drop-down panel folding back into the bar no longer pops a sliver of itself back out a moment after it looked closed, which made it seem to close in two steps (most noticeable with a low damping in Studio's motion settings). It now slides home and stays there, and a hidden sidebar no longer peeks back in after sliding away. Opening keeps its springy feel, and your motion speed, spring settings and reduced motion still apply.
- **Studio's mixer sets your music player's own volume.** Some players, such as Rufin, keep their own volume and put it back every time you play or pause, so a level set in Studio → Audio & media used to jump back. The row of the player the media panel follows now shows and sets that player's own volume, just like the shell's sound panel, whenever the player lets you change it. Other apps keep their usual sliders. You can also set it from a terminal with `mandara msg media volume set 40`.
- **The Mandara emblem shows on Mandara Login.** The default Mandara design hid its logo, so the phoenix only appeared in the Midnight card design. It now shows above the keyboard pill in the Mandara design too, including on login screens installed before this update (a logo you had moved keeps its place and setting). Turn it off with **Show a logo** in Studio → Login screen.
- **Jannah shows something new each time you open it.** Opening the Jannah panel or the sidebar used to bring back the same verse or hadith all day. Now every open picks a fresh one at random from the Qur'an and hadith you chose, never the one you just read or one of the last 16 you saw, and Jannah remembers them across restarts. A panel and a sidebar card open together still show the same reminder. _Next_ on the reminder brings another fresh one and _Previous_ goes back through the ones you saw. Each reminder shows its own number, such as #104 of 230, which stays the same for that verse or hadith. The desktop widgets keep theirs for the day (or the hour) and avoid what you saw lately, and today's step still changes once a day. The Qur'an's ayah of the day and Hadith's hadith of the day stay as they were.
- **Hold to confirm keeps holding when the mouse moves.** In the power menu, nudging the mouse even a pixel while holding Log out, Restart or Shut down used to cancel the hold, so it rarely finished with a real mouse. Now the hold lasts as long as the button stays down on that entry, and ends when you let go or slide onto another one.

### Under the hood

- **Pure Wayland, guarded.** Mandara has never needed X11, and now a test keeps it that way: the build fails if any X11 library ever slips into its dependencies. A new informational check also type-checks Mandara for FreeBSD, to show how far a port would be.

## 0.23.0 — 2026-11-09

A different shape for every character. Mandara Studio uses less memory.
Notes keep edits made in other apps. Clearer Copy feedback on the website.

### New

- **A different shape for every character.** The password field on the lock screen and on Mandara Login now shows each typed character as one of ten small, soft shapes (circles, rounded squares, triangles, diamonds, clovers and more) that pop in gently and shrink away when you delete them. Shapes never repeat side by side and never depend on what you typed, and each new attempt shuffles them. Prefer the classic look? Choose **Password symbols → Dots** in Studio → Lock appearance, or **Hide typing as → Dots** in Studio → Login screen. Reduced motion turns the animation off.

### Improved

- **Mandara Studio uses less memory.** Pages hand back their pictures when you leave them, images shrink without a full-size temporary copy, and searching, the sidebar and the Plugins page stop rebuilding text and copying plugin details on every frame. Over a tour of Studio's heaviest pages, its peak memory fell from 205 to 175 MiB, its memory after returning Home from 175 to 166 MiB, and its graphics memory from 100 to 73 MiB (release builds, median of three runs).
- **Notes keep edits made in other apps.** If another editor changes or removes a note's file while you are typing the same note in the Notes panel, Mandara no longer overwrites it. The panel keeps your text and says the note changed elsewhere, your other notes still save, and your next edit replaces the outside version on purpose, or recreates the note if its file was removed. (#111)
- **Clearer Copy feedback on the website.** Screen readers now announce "Copied" again each time you press Copy, the message clears after a few seconds, and the instructions shown when copying is blocked stay until you try again. (#111)
- **A clearer main menu.** Your name, login, uptime and version now sit on a soft dark scrim that keeps them readable on any wallpaper, light theme included. The rail no longer repeats the Studio and power buttons from the header: it holds the menu's pages, then, under a divider (and a "Panels" caption in the full rail), the panels it opens; Reload config moved to Apps & tools. Quick-toggle tiles give their detail line more room, so longer network and device names fit before they're cut off.
- **Pick how your sliders look.** The volume, brightness and mixer sliders keep their familiar look by default (the fill, a small gap, an upright handle and the rest of the track ending in a dot), and Studio → Themes has a new **Components** section where you can switch them to _Continuous_ (one track with a short grip), _Pill_ (a round knob that stretches into a pill while you hold it), _Wavy_ (a gentle wave along the fill that flows while you drag) or _Segmented_ (ten rounded steps). Every design is shown as a real slider you can drag to try before you pick it, and the slider handle setting sits right under them. Icons, right-to-left languages, muting, touch dragging and reduced motion work the same in every design.
- **Put the launcher button anywhere in the dock.** The dock's launcher button now lives among your pinned apps: drag it to the start, the middle or the end, drag it away or use its right-click menu to remove it, and bring it back with **Keep the launcher in the Dock** in the dock's right-click menu or **Add the launcher** in Studio → Dock, where it's listed and reordered with your apps. Your dock keeps its button where it was when you update (a button at the end moves just after your pinned apps).
- **Widget pictures that show the widget.** In Studio → Desktop widgets, every Desktop info picture now shows its widget filled with sample data, marked "Preview": a sample machine, a week of screen time, a day of prayer times, a GitHub year, exchange rates, AI usage and a shelf of games. No more empty boxes, lone icons or lines of grey text, and the search field fills its tile. Painting these pictures never reads your machine, your logs or the network.
- **Friendly empty desktop widgets.** When a desktop widget needs setting up or has nothing to show yet, it now says so properly: its icon in soft rings, a short title, one helpful line and, where a setting fixes it, a **Set up in Studio** button that opens that widget's settings or the plugin to switch on. GitHub contributions, exchange rates, AI usage, games, screen time and prayer times all do this, on light and dark wallpapers alike. Prayer times no longer disappears when its plugin is off, and screen time says when its plugin is off instead of showing old days.
- **A tidier machine card and screen time.** The machine card centres its logo beside the text (a screen glyph on a soft tile when there's no distribution logo), draws a smooth line under your user@host and shows your theme's colours as a row of round dots. Screen time's total is a little smaller, so the days and apps under it carry the widget.
- **Read every word of a verse or hadith.** The Jannah, Qur'an and Hadith sidebar cards, the Hadith panel's hadith of the day and Jannah's step evidence fold long text to a few lines that end on a whole word. _Read more_ (or a click on the text) unfolds the card in place: it grows smoothly, the sidebar scrolls when it needs to, and _Show less_ folds it back. Tab and Enter work too. _Open in the reader_ opens that very item with every word, its chain of narrators and grades. A desktop widget says _Read more_ when it had to shorten an item, and clicking it opens that verse or hadith in its reader instead of the panel's front page. Jannah's sidebar card now shows the same reminder as its panel.
- **Fresh reminders every time.** _Next_ and _Previous_ never land on the item you were just reading. Jannah's and Hadith's daily or hourly rotation keeps the last few items away from the start of each new round, Jannah's desktop widget walks its own list of items that fit instead of showing one twice, and the Jannah and Hadith readers stop at the end of a list instead of wrapping back to the first item. Jannah's reminder shows where it stands in its round, such as 12 / 230.

### Fixed

- **You can resize and move a screenshot selection.** In the screenshot tool, drag a corner or edge handle to resize the area you picked, or drag inside it to move it; only a press outside starts a new selection, and a stray click no longer throws your selection (and its annotations) away. The handles are easy to catch with the mouse or a finger, the pointer changes to show what a drag will do, and the selection stays on the screen. With "Capture on release" on, only letting go of a new selection captures; resizing or moving one never does. While an arrow, box or circle tool is active the handles hide and dragging draws, as before.
- **Touchscreen taps now work in the shell and Studio.** Tapping a bar item, a panel control or anything in Studio, including its close button, works like a click. Swiping scrolls lists and pages, and a finger on a slider drags it. Your mouse keeps working exactly as before. (#130)
- **Every launcher look tells you what you can type.** The empty search field in Classic, Grid and Beacon now lists the same prefixes, taken from your settings: `/` slash commands, `=` calculate, `!` to ask the AI Shell Agent while it's switched on, and each search provider you have on with the prefix you gave it. Beacon used to show only a generic line. Changes in Studio show up while the launcher is open.
- **The launcher follows search settings while it's open.** Turning a search provider on or off, or changing its prefix, in Studio or the config file now applies to an open launcher straight away. A Beacon mode whose provider you switch off closes back to plain search instead of staying stuck. (#111)
- **Your theme's name is translated even when typed by hand.** Studio's current-theme heading now shows the translated name when the config names a built-in theme in another spelling, such as `Rosé Pine` or `tokyo_night`. Your own themes keep the titles you gave them. (#111)
- **Drop-down panels stay open while you use them.** A click inside a bar panel or the main menu now always counts as using it, so a short focus change right after it (switching light and dark, a keyboard or mouse coming or going, the compositor rearranging its layers) no longer closes the panel under your pointer. Pressing a key while you rest on a panel no longer reads as leaving it either. Moving away, clicking outside, Escape and switching to another app still close it.
- **The machine card no longer looks broken.** Its gallery picture, and the moment before your machine had been read, showed a lone "@", a dash and "Uptime: 0 min". It now waits for the real values and leaves out anything it doesn't know yet instead of showing a zero. In demo mode it names the same made-up parts as the Resources panel, so screenshots never show your hardware.
- **No more cut words or stranded vowel marks.** Shortened Arabic and translations, in the shell and on desktop widgets, now end after a whole word, and a letter never loses its tashkeel where a line is cut. The Qur'an's desktop widget always gets the ayah of the day whole.
- **Playing or pausing no longer brings an app's old volume back.** Some music players keep their own volume and put it back on their sound every time you play or pause, so a level you set for the app in the sound panel or sidebar jumped back (from 25 % to 51 %, for example). The row of the player you control from the media panel now sets that player's own volume, the same level as the player's own slider, so it stays where you put it. Other apps, and players that don't let you change their volume, keep their usual per-app slider.
- **The password field holds still while you type.** On the lock screen every new character re-centred the whole row, so all the dots slid sideways with each key press; on Mandara Login the same happened in right-to-left languages, and long passwords hid their newest characters. Symbols now start from a fixed edge and keep their places as you type or delete, and a full field scrolls by one so the newest one stays in view, in every language and at fractional scales.

### Under the hood

- **Fewer needless rebuilds in git worktrees.** The build no longer treats every build in a linked worktree as changed, which rebuilt most of the workspace each time. It now watches the checkout's real `HEAD` and branch, so the embedded revision also follows new commits. (#111)
- **Documented helpers and test rules.** The background workers, saving and image-rendering code have fuller explanations, and the development guide describes how the desktop tests own, tear down and stop restoring their private desktop. (#111)

## 0.22.0 — 2026-11-07

Copy any panel as an image. Motion that suits you. Swipe notification
history away. More apps in your colours.

### New

- **Copy any panel as an image.** A camera beside the pin and float controls copies the visible panel straight to your clipboard and confirms with a green check. Floating panels have it too, including third-party plugins. Captures stay off the UI thread and release their working pixels when finished or cancelled.
- **Motion that suits you.** Choose a spring preset, replay a live preview, follow the desktop's reduced-motion preference, soften bounce and set transition speed separately for each shell surface. Existing tuning stays yours. (#102)
- **Swipe notification history away.** Drag a card left or right in the notification panel or sidebar to dismiss it. Vertical scrolling and small drags keep the card; Studio has an off switch and distance control. (#119)
- **More apps in your colours.** Cava, tmux, Zellij and Spicetify now have opt-in palette exports in Studio → Themes → Other apps, with generated files that preserve your own configs. (#123)

### Fixed

- **More reliable local commands.** Opening the Qur’an, Jannah or calendar opens its panel. The agent keeps alternative commands available after compilation, respects light/dark mode and explicit values, and uses FunctionGemma’s native tool-call format for arguments. Selecting an alternative compiles a fresh preview; selecting one step runs only that step.

- **Keep the main menu open while choosing a theme.** A temporary loss of layer-surface activation without another app taking focus no longer dismisses the panel under your pointer. Outside clicks, Escape and switching apps still close it. (#113)

## 0.21.0 — 2026-11-07

Your desktop, in your own words.

### New

- **Your desktop, in your own words.** Enable the AI Shell Agent in
  Studio, download its models, then type `!` in any launcher look. Review the
  exact shell actions before pressing Enter. Inference runs offline on your
  CPU, keeping inference off the UI thread so the desktop stays responsive.
  Its worker exits when finished, cancelled or closed. Studio has
  verified, resumable model downloads and a test bench that never runs commands.

## 0.20.0 — 2026-11-07

Share a complete reading card. Write on your desktop. A clearer launcher
placement map. More Qur'an reciters.

### New

- **Share a complete reading card.** Qur’an, Hadith and Jannah have an Image
  button beside text copy. It copies the whole entry with its current design,
  reference and displayed meaning, including content beyond the panel’s scroll.

### Improved

- **Write on your desktop.** Edit tasks and Markdown notes directly in their
  widgets, without opening a plugin panel. The checkbox still ticks a task;
  its words open the editor. Save failures and conflicting edits keep your
  text available, and a failed new-note write leaves no phantom note behind.
- **A clearer launcher placement map.** Studio shows the selected position
  beside a compact map, with keyboard-accessible choices and a Preview button.
- **More Qur'an reciters.** Choose Yasser Al-Dossary, Abdulrashid Sufi or
  Abdul Basit Abdul Samad in Studio. Yasser is the new default; saved
  Alafasy and Al-Ajamy choices use it without changing your settings.
  Sufi's chapter downloads show progress and keep their ayah timing for
  listening offline.

### Fixed

- **Fresh language and theme in plugin cards.** Soundscapes captions and
  progress rows follow language and colour changes without waiting for their
  underlying data to change. World Clock follows language, date-format and
  time-zone changes immediately too.
- **Less work while scrolling Launcher settings.** Studio prepares app names,
  icons and ranking data in the background and shares them between rows,
  instead of rescanning applications during scrolling. (#125)
- **Launchers follow compact bars.** Attached left and right positions align
  with the ends of a notch, micro pill or island instead of the screen corners.
  Button morphs keep that alignment and stay within the display. At a Notch
  end, the launcher and bar share one continuous outer curve.
- **Smoother after startup.** The shell leaves its executable in the kernel’s
  file cache instead of forcing it to be read from disk again during cleanup.
  It also leaves file mappings under kernel control, avoiding a race with
  temporary font and driver mappings.

### Under the hood

- **Quieter image decoding.** Clipboard previews decode one at a time and stop
  when their view closes. Clipboard and media caches request memory reclamation
  after releasing images, using the existing system allocator. Rapid track
  changes keep only the latest pending artwork request, and late results cannot
  bring back artwork or lyrics after a view closes.
- **Lighter plugin switches.** Enabling and disabling plugins no longer copies
  or retains unrelated plugin settings when other preferences change.
- **Shared theme labels.** Palette copies and color transitions share their
  name instead of allocating another copy for each frame.
- **Less temporary work.** Input regions reuse their frame buffers, network
  totals avoid temporary lists, and process sampling reuses small file buffers
  while reading CPU tables without a size limit. Plugin text and image
  conversions keep their existing storage when possible.
- **Safer tray icons.** Invalid icon dimensions are rejected before pixel-size
  arithmetic can overflow.
- **Less repeated work in plugin views.** Clipboard previews and selection share
  one layout, media seek controls keep their gesture geometry, and network
  charts read their existing history without keeping a second sample copy.
  Prayer times reuse resolved settings and keep their fixed daily timeline
  without a temporary event list. Search results keep reusable indices, and
  clipboard rows share their action state instead of rebuilding callbacks.
  Album art and sharing or dock previews consume their resized image buffers,
  and temperature rows borrow their readings and labels. Several plugin
  selectors also read text settings without making temporary string copies.
  Feeds, home controls and the faith plugins resolve their text and list settings once per
  config or language change. Daily progress snapshots also avoid repeated
  date formatting while a view animates. Keyboard badges compare borrowed
  labels, and Phone Connect filters its existing device list directly.
- **Shared font settings.** Text and clock draws reuse their empty and
  tabular-number feature lists while custom font changes stay independent.
- **Lean bar geometry.** Joined columns keep their two corner flares inline,
  and group capsules calculate their bounds without a temporary list.
- **Lighter clock and break updates.** The meeting planner keeps its drag
  geometry between frames, and break reminders follow their own effective
  settings without copying unrelated plugin preferences.
- **Background saves for notes and tasks.** File writes stay off the UI thread
  and keep their request order. Rapid task changes share a save, commands
  report disk failures, and a partly saved note can retry its filename or
  index without creating another copy. `shell state` also reports when a
  desktop editor is ready for keyboard input.
  Unreadable notes keep their original contents while other notes stay usable;
  drafts stay available for retry once the file can be read again.
- **Quieter distribution packages.** Language packs are staged separately
  from compiled binaries, avoiding a misleading packaging warning while
  keeping every language in the finished packages.
- **Safer release downloads.** The release job uses the current artifact
  download action and rejects corrupted build artifacts before signing.

## 0.19.1 — 2026-11-06

Copy installation commands. Fresh desktop pictures. Theme cards fill their
space. Keyboard navigation in Beacon.

### Improved

- **Copy installation commands.** The website and its guides offer a Copy
  button beside code examples, with keyboard access and clear feedback when
  copying succeeds or the browser blocks it.

- **Fresh desktop pictures.** The README keeps its familiar widgets with
  the repaired sticky notes on a new wallpaper. Its banner now says twenty
  languages, matching the available language packs.

### Fixed

- **Theme cards fill their space.** Main menu → Look → Themes uses the
  available grid height, and built-in names follow your language in the
  menu and Studio. Custom theme names stay as you wrote them.

- **Keyboard navigation in Beacon.** Its search and mode buttons are reachable
  with Tab and Shift+Tab, with visible focus and Enter or Space to select
  a mode or app category. (#120)

### Under the hood

- **Cleaner portable builds.** Linker tuning checks for support, avoiding
  ignored-option warnings with other linkers.
  CI and release uploads use the current artifact action to avoid its older
  runtime deprecations.

- **Reliable integration tests.** The private KeePassXC server listens before
  client requests arrive, and its waits have a deadline, preventing a CI hang.

- **Clearer helper contracts.** Internal documentation explains policy cache
  limits, view lifetimes, Studio routing and native output sizing. (#111)
  Performance figures now distinguish settled memory from startup peaks
  and describe the measured release setup.

## 0.19.0 — 2026-11-06

Bars and sidebars share one focused settings page, with clearer installation
steps and less repeated work behind the desktop.

### Improved

- **A clearer launcher icon.** The phoenix fills more of its button, and
  its icon chooser includes thirteen distinct colour SVG alternatives.
  Icons decode at their drawn size.

- **Bars in Studio.** Bar layouts, side bars, sidebar cards, panels and
  edge actions have their own tabs on one page. Existing settings and
  Studio shortcuts keep working, and translated directions use the tab labels.

### Fixed

- **Video wallpapers reach every edge.** They fill the screen at fractional
  display scales, including the solid color around centered and fitted clips.

- **Store checks can recover from a busy refresh.** A lock timeout reuses
  the last valid policy within its existing age limits, preserving blocked
  entries without starting another refresh. (#111)

- **Script fonts stay readable.** Hindi and Marathi text can use their
  selected script font directly, while primary font validation still
  protects text measurements.

- **Installer retries are clearer.** Numbered stages confirm the release
  signature and archive checksum, completed downloads show their sizes,
  and exhausted signature-download retries stop before fetching the archive.
  Manually downloaded binaries also stop when verification is unavailable,
  unless you explicitly choose `--no-verify`. (#115)

- **No bright wallpaper corners beside the Notch bar.** The power menu
  and attached launcher dim the wallpaper around the bar’s actual shape. (#114)

### Under the hood

- **Temporary folders can use symbolic links.** Resource tests accept
  folders reached through a symbolic link. (#111)

- **Reuse plugin views.** Theme and geometry edits keep the bar and sidebar’s
  live plugin slots.
  Wallpaper scheme previews cache their five displayed colors and reuse
  them when you return to a seed or mode.

- **Less background work in the dock.** It checks window geometry only for
  Smart hiding and keeps its slots cached across unrelated service updates.
  Media position updates and screen-time readouts avoid copying retained
  track data and history.
  Switching Feeds, Home Assistant or Phone Connect off releases their
  cached snapshots, including while an older request finishes.

- **Shared OCR dependencies.** Text recognition shares newer geometry,
  random-number and iterator libraries with the rest of the shell.
  Compatible dependency updates also cover configuration parsing, downloads,
  archives and background tasks.

## 0.18.0 — 2026-11-05

Easier sound switching, clearer menu cards, and fixes for notification focus
and compositor previews.

### New

- **Mandara speaks Portuguese, Marathi, Vietnamese, Telugu and Swahili.**
  Choose yours in Studio → General → Language, or follow the system
  language. Translations ship as separate language packs.

- **Choose speakers and microphones where you adjust volume.** Click the
  current device in Sound or the sidebar to pick another one. The lists use
  your labels and hidden-device choices and follow devices as they connect
  and disconnect. (#109)

### Improved

- **Plugin updates stay focused.** CI status and connected tools keep their
  cached views when unrelated services change. Closed panels stop their
  refresh ticks, and CI's running indicator respects reduced motion.

- **Widget previews show the real layout.** Jannah, Hadith and Qur’an cards
  use clearly marked examples instead of generic fallback icons.

- **Language packs cover the login screen too.** All twenty interface
  languages use separate packs, including the greeter’s own wording.

- **Community store moderation stays current.** Account and plugin rules can
  hide listings or block installs and updates without a Mandara release.
  Direct installs follow the same rules; plugins already installed keep
  running.

- **Theme cards show the theme.** Looks → Themes uses compact material
  previews, clearer names and a selected marker, with visible keyboard focus.
  User themes load in the background while the menu is open.

- **Home cards follow your menu decoration choices.** Clock, media, volume
  and quick toggles share the patterns, surfaces and shadows used by Apps &
  tools. Active switches keep their on/off highlight.

### Fixed

- **Restart keeps your latest preferences.** Pending edits are saved before
  restarting, manual light or dark overrides survive automatic-theme
  restarts, and invalid configuration files are protected from replacement.

- **Video wallpaper keeps its margins.** Playback retains the chosen fill
  around contained or centered pictures while overview roots stay transparent.

- **Studio leaves finished pages alone.** Late wallpaper and generator
  previews cannot restore released images or queue hidden work. Home and
  Performance sampling follows navigation and window visibility.

- **Community search stays on your query.** Reopening the store keeps the
  search shown in its field while checking the latest moderation rules.

- **A notification can bring its app forward.** Clicking a notification can
  focus its existing window even without a sender-provided click action.
  Advertised actions still open their own content, and app lookup avoids
  ambiguous matches and duplicate launches. (#107)

- **Keep Umbriel's overview clear.** The wallpaper layer no longer contributes
  a redundant solid rectangle to workspace previews. Desktop wallpaper and
  transitions keep using their existing buffers. (#110)

- **Quieter popup teardown.** Closing windows stop requesting frames, and
  notification popups use your configured panel font. Hyprland keeps a valid
  client snapshot if only the optional monitor lookup fails. (#111)

- **Prepare wallpapers safely on several displays.** Concurrent outputs use
  separate temporary files when preparing the same cached wallpaper.

### Under the hood

- Changed helpers and regression tests document their ownership, validation
  and teardown boundaries.

## 0.17.0 — 2026-11-05

Four connected tools, more desktop styles, and public widgets for login and
lock screens, with clearer previews and setup checks.

### New

- **Ten more ways to dress your desktop.** Add word, split-flap, glass-tube
  and binary clocks; date tickets, perpetual cards and a moon calendar;
  weather ribbons, thermometers and a humidity rose. They belong to the
  existing widget families, so Mandara still ships 77 first-party plugins.
  Word clocks use natural Turkish time phrases.

- **Put widgets on your sign-in screens.** Login screen → Layout and Lock
  appearance have a widget gallery, a copy-from-desktop option and placement
  controls. Both start empty. Only public, passive kinds are offered;
  weather needs a separately chosen public location. Plasma keeps its own
  secure locker, with a clear explanation in Studio. World clocks have
  public default cities; copied decoration text remains public; copied
  countdowns leave private desktop titles and dates behind. Embedded and
  full-screen previews stay offline. Forecast requests start only for
  widgets that actually display weather; palette labels follow each widget’s
  chosen language. Lock widgets appear promptly when background painting
  finishes, even after the entrance animation settles.

- **Four optional connected tools.** Translator, Phone Connect, Feeds and
  Home Assistant are first-party plugins. Translate when you ask, keep up
  with subscriptions, reach your paired phone and control your home from
  native panels. Mandara now ships 77 first-party plugins, each with its own
  artwork. Feeds ask for the final address when a server redirects; remote
  API keys use HTTPS. Key settings recheck the keyring when reopened and
  stop reading on close. Home Assistant favourites load individually and
  skip removed entities without hiding connection failures. Replacement keys
  stay saved when settings are closed and reopened during a write.

### Improved

- **Find missing icon themes.** Maintenance reports missing icon themes and
  opens Themes so you can choose a replacement without resetting your
  selection. (#87)

- **The project, a click away.** Studio’s About header has playful GitHub
  and Discord links that move gently on hover and respect reduced motion.

### Fixed

- **Switch to the window you picked.** Alt+Tab hands focus back after its
  overlay closes. Program keybindings also accept `exec`, and Hyprland
  instructions use its current Lua commands. (#105)

- **Capture the display you are using.** Screenshots and window or region
  selection follow the focused output, including monitors to the left of the
  rest of the layout. Frozen frames stay on the display they came from. (#106)

- **Icons that say what they do.** Quotes, wallpaper tools, widget menus and
  settings use symbols for their purpose. Sparkles are reserved for AI;
  procedural artwork uses flowing contours and a paint drop.

- **Tell centered bar presets apart.** The Micro pill and Dynamic island
  thumbnails use the bar’s real compact geometry and show their different
  item arrangements. (#103)

- **Sharper widget previews.** Calendar, sky and visualizer pictures fill
  their cards and follow display scaling. Media styles have labelled sample
  previews instead of empty tiles, in light and dark themes. Toggle and
  slider examples and current palette colours fill their tiles too. (#101)

- **Keep the login preview current.** The login designer keeps clocks and
  public widgets current while its preview is visible, including across
  midnight. Digit rolls finish smoothly, and enabling seconds takes effect
  without waiting for the next minute.

- **Dry runs stay compact.** The installer keeps its one-line heading on an
  interactive dry run and leaves the setup menu closed. (#66)

- **Keep CPU groups within the whole machine.** Process hunter and Resources
  cap grouped totals at 100%; hot-process highlighting follows the sampler’s
  host CPU count. Includes Hedayatbakhshi’s follow-ups. (#68)

- **Fast clipboard paging keeps up.** A quick wheel movement turns all
  requested pages and keeps the leftover distance for the next movement.
  Builds on Hedayatbakhshi’s keyboard navigation. (#70)

- **A quieter website in dark mode.** The compositor section and expanded
  questions follow the page’s theme with a subtle surface accent, readable
  links and visible keyboard focus.

- **Keep desktop forecasts live.** With weather enabled, a desktop weather
  widget keeps the forecast service running without a bar or sidebar item.
  New weather-card labels follow the widget’s reading direction. Daily
  ranges follow the forecast location’s current date, even when a refresh
  fails overnight.

- **Smoother battery rings.** The Power panel’s charge arc and round marker
  keep their smooth edges at normal and fractional display scales. (#104)

### Under the hood

- Snipping, eyedropper and login widget images keep one CPU pixel buffer
  after painting. GPU uploads avoid another image copy, and native builds
  leave out unused browser shader translation.

- Clipboard history shares its text between the service, panels and launcher.
  Window previews move their captured pixels directly to the renderer, and
  closing a window releases its preview without reopening the switcher.

## 0.16.0 — 2026-11-05

Put the power menu where you want it, plus a round of fixes for Sway, the
installer, display reconnection and native KWin support.

### New

- **Choose which screen corners are rounded.** Each corner can be switched
  off separately, and adjacent displays can keep their shared corners clear.
  Find these controls in Studio → Sidebars & hover → Screen corners. (#73)

- **Keep dock bounces for music time.** Studio → Dock → Behaviour has an
  optional **Bounce only while music plays** setting for launch and
  attention animations. Paused or stopped playback leaves them still. (#82)

- **Save a setup for just your bar.** Profiles & backup now offers a
  **Bar** scope, and the bar presets include a system-monitor arrangement.
  Applying a bar preset keeps your own items unless you explicitly choose
  **Replace bar items**. Desktop widgets stay as you left them. (#73, #81)

- **Capture all your displays at once.** The screenshot panel's
  **All displays** action saves or copies the whole desktop in one image,
  respecting monitor positions and different scales. The same action is
  available as `mandara msg screenshot all`. (#79)

- **The installer opens on a setup screen.** `mandara install` now starts
  with the MANDARA wordmark and an arrow-key menu: pick the compositor to
  integrate with (the list starts on one you already have; left alone, the
  row stays on _detect automatically_ and `setup` picks what's running),
  switch autostart and Mandara Login on or off, then choose Install. A
  choice you pass as a flag is left out of the menu, and `--yes`,
  `--dry-run` or a run without a terminal behave as before, with the
  one-line title. Canceling either menu leaves the installation untouched.
  Thanks to @Hedayatbakhshi. (#66)

- **Mandara now runs on Plasma Wayland with a native KWin driver** (#45,
  #50). The bar follows virtual desktops and windows, and the dock and
  switcher control windows through Plasma’s own protocols. Clipboard history
  also works through the shared data-control protocol. Setup can add
  Mandara’s startup entry without changing KWin’s settings. Studio explains
  which settings stay in Plasma System Settings, and lock requests use
  Plasma’s secure locker.

- **Choose where the power menu opens.** Studio → Power & idle → Session
  menu → _Position_ puts the edge dock on the left or right side, or at the
  top or bottom center. At the top it hangs from the bar as one piece with
  it, curves and all, just like the drop-down panels; next to a floating
  bar it opens as a card, and if the bar is on another edge it hangs from
  the screen edge (the preview tells you which). The default stays the side
  opposite the sidebar. (#57)

### Improved

- **The clipboard answers the keyboard and the wheel.** Arrow Up and Down
  move through the list and turn the page when they reach its end, Enter
  copies the entry under them (or pastes it, where the panel is set to
  paste), and the wheel now turns pages instead of doing nothing. Search
  keeps its own keyboard focus, hidden entries cannot stay selected, and
  a change in scroll direction discards the old wheel distance.
  Thanks to @Hedayatbakhshi. (#70)

- **A new home for Mandara.** The website has interactive Look previews,
  a tour of Studio and desktop widgets, and a clearer installation guide.
  It follows your light or dark theme, respects reduced motion, and keeps
  keyboard focus visible when a question is open.

- **A shorter, friendlier first install.** The new download command shows
  the phoenix and real download progress, picks the right Linux build,
  verifies the signed archive before opening the installer, and passes your
  configuration options through unchanged. Interrupted downloads report a
  failure, package-manager questions can read your terminal normally, and
  relative installation paths stay relative to where you ran the command.
  Downloads stay on HTTPS, temporary files are removed even after a failure,
  and the verified installer uses your cache when `/tmp` blocks programs.
  Its translated hints follow your terminal language, including in help.

- **The installer can start before keyboard libraries are installed.**
  Keyboard support loads when it is first used, so a fresh Linux system
  can run the installer and let it install the packages it needs.
  With `--no-deps`, shortcut checks explain which library is missing and
  leave configuration alone.

- **A lighter first test build** (#64). Tests no longer inherit the
  interactive shell’s dependency optimization or keep incremental caches.
  The development guide explains focused checks, timing reports and optional
  local linkers; the full workspace checks still run in CI.
  CI's build and test steps now share that profile instead of compiling
  the dependency tree twice with different optimization settings.

- **Guides that match today's shell.** The docs show the power menu at the
  top centre and at the side, each Look's picture follows your page's light
  or dark theme, and old panel captures that no longer looked like Mandara
  are gone.

### Fixed

- A bar preset stays selected after you apply its style while keeping your
  own items. Manual layout or item changes clear that selection. (#81)

- Installation finishes with translated first steps in every language.

- Installing or removing an application updates its dock pin and icon
  without a restart; missing saved pins stay hidden.

- Resetting a page keeps removed plugins out of its layout until you
  restore them.

- **KWin setup explains availability failures.** Only installed KWin
  appears in the picker. Failed probes keep their actual cause in setup
  and Studio, without treating them as configuration or shortcut errors.

- The download command preserves the installer's normal file permissions.
  Unnamed displays retain their logical size alongside named monitors, and
  Hyprland refreshes window state as soon as its event connection opens.

- **Reach clipboard matches after searching.** Tab moves from the search
  field to the results; arrows select and Enter uses the selected copy.
  Editing the search or a collection name keeps its own keyboard input.

- **Studio has one set of window buttons.** Its title bar now requests
  client decorations and yields to compositor-provided controls when
  those are required. (#89)

- **Reset-page summaries count custom arrangements too.** Restored bar
  items, side-bar groups, dock pins and stacks, and sidebar tabs no longer
  appear as “All defaults” when they differ from the defaults. Resetting
  their page restores those lists too. (#88)

- **The dock skips pinned apps that are not installed.** Their pins stay
  saved and return when the app is available; a running window still
  appears even when it has no launcher entry. (#73)

- **Frame timing stops showing an old interaction as a live frame rate.**
  Idle redraw history no longer produces a current cadence, and Studio
  labels the measurements as CPU view builds and redraw intervals. The
  dock's separate view contributes its own animation samples too. (#84)

- **Tailscale detection handles a shorter desktop PATH.** Mandara also
  checks common package locations and distinguishes a broken executable
  from a missing installation. The missing-package panel links to its
  official Linux download instructions. (#73)

- **Icons follow Plasma's selected theme too.** When no theme is chosen
  in Studio, Mandara reads Plasma's icon preference as well as GTK's. (#73)

- **Screenshots use KWin's own capture service on Plasma**, including
  monitor names, cursor choice and full-resolution pixels. (#78)

- **External brightness setup remembers the next boot.** Working I²C
  access no longer skips the installer's offer to load its module at
  startup, and a failed module load is reported. (#77)

- **The bar picker only offers things it can draw.** Desktop widget
  families and background tools stay in their own galleries instead of
  being added to the bar as invisible items. (#73)

- The Bengali input-seat hint and Persian login-screen choice are clearer.

- **Recover even without keyboard libraries.** Restoring a backup works
  without libxkbcommon and leaves the restored files in place. Shortcut
  checks explain a missing library before changing anything, without
  offering to retire conflicts that could not be checked.

- Display changes recover even when both geometry queries fail. A stale
  monitor list cannot give a new display another monitor’s name or dimensions.

- **The process table counts the whole machine.** A busy build used to
  read "405.5%" for `rustc`, because the list measured each process
  against a single core while the Resources panel measured all of them.
  Both now show a share of your whole machine, so no row goes past 100%,
  and the _hot_ colour still starts at the same amount of work as before,
  including when Mandara runs with a CPU quota or affinity limit or CPUs
  are brought online or taken offline.
  Thanks to @Hedayatbakhshi. (#68)

- **First-install instructions account for your current terminal** (#72).
  If you added Mandara to PATH, the installer asks you to open a new
  terminal before using its commands. It also points to Studio in your
  application menu. Plasma Login Manager is recognised when switching to
  Mandara Login.

- **The website header stays readable in both themes.** The page and its
  transparent banner now follow the same theme, and the browser tab shows
  Mandara’s phoenix. Code examples keep their syntax colours with readable
  contrast in light and dark mode.

- **A slow compositor reply no longer holds up the first frame.** Initial
  workspace and window queries run in the background before the shell
  follows the live event stream.

- **Locking from a hot corner keeps the shell responsive.** Waiting for
  the secure lock screen now happens in the background.

- **Tape stays attached to notes.** The notes desktop widget uses the same
  corner strips as the to-do card, anchored to its visible paper. A header
  or extra frame padding no longer leaves the strips floating above it.

- **Source installs check the Rust version the dependencies actually need.**
  An older toolchain is updated before the build instead of failing partway
  through compiling the WebAssembly runtime.

- **The bar and dock come back when a display reconnects** (#63). Switching
  a monitor between computers, unplugging it or changing its resolution no
  longer leaves that screen without its shell. Other displays keep their
  surfaces, and your display assignments stay as you set them. A temporarily
  unavailable display query is retried without replacing working surfaces.
  If the compositor still omits a connected output, its last known logical
  size stays in use until a complete update arrives.
- **Installing again keeps your shell profiles safe** (#49). A leftover
  installer comment no longer removes the next setting. Profile updates
  preserve symlinks and permissions, and a failed write leaves the original
  intact. Changing the installation folder also refreshes old PATH entries
  when the new folder is already on PATH.
- **Named Sway workspaces work with automatic bar hiding and the window
  switcher** (#49). Includes can mix literal and wildcard characters, and
  shortcut conflicts use the variable value at the shortcut's own line.

- **Bar panels no longer hide behind the sidebar** (#62). With the sidebar
  open, a panel such as Power or Weather used to open partly underneath it,
  so the sidebar's cards looked washed out over the panel. The panel now
  moves aside and opens next to the sidebar. On a screen too narrow for
  both, it opens on top of the sidebar, fully opaque.

- **Empty panels look right again** (#61). In short panels such as Wi-Fi's
  _No networks found_ and Bluetooth's _Bluetooth is off_, the icon sat high
  in its round badge and the badge ran into the title. The badge now shrinks
  to fit, with its icon centred.

- **The installer's PATH lines survive unusual folder names.** A home
  folder with spaces, quotes or a `$` in its name now ends up on your PATH
  as it is, in bash, zsh and fish alike, and installing again to another
  folder replaces the old line instead of keeping it. (#49)
- **Pressing Ctrl-D at an installer question means No.** Enter still picks
  the suggested answer, but a closed or failing terminal no longer says yes
  for you. (#49)
- **The launcher no longer vanishes when reopened quickly.** Closing it
  before it had fully appeared and opening it again right away could make
  it close itself two seconds later. (#49)
- **Sway: every workspace is reachable.** A workspace named with quotes now
  gets the right command, a named workspace such as `web` no longer blocks
  a numbered one that doesn't exist yet, and its id no longer changes when
  other workspaces come and go. (#49)
- **Sway: your config is read the way Sway reads it.** Includes with a
  wildcard in a folder (`conf.d/*/keys.conf`) or several files on one line
  are followed, a `set $mod` you change later counts with its new value, and
  a line that merely mentions `[ERROR]` (say, in a notification) is no
  longer taken for an error. (#49)
- **The shortcuts list keeps whole workspace names.** A Sway bind to
  `workspace "dev ops"` now reads "Go to workspace dev ops", and River binds
  with `-layout` show the right action. (#49)
- **The NixOS setup message speaks your language.** When your compositor
  config comes from Nix, the explanation of what to add is translated into
  all 14 languages. (#49)

### Under the hood

- Release jobs keep GitHub write credentials out of dependency builds and
  use them only for publishing and pushing release metadata.

- **Release builds use an immutable checkout action.** CI and packaging
  share the same verified action commit. Setup's availability tests also
  find their fixture programs through PATH, including on NixOS.

- **Build cleanup releases its locks promptly**, even when another tool
  starts at the same moment, so unused build caches can be removed reliably.

- **ARM builds avoid an unsupported linker option.** Packed relocations
  are requested only on architectures GNU ld supports, keeping ARM build
  output clear of the ignored-option warning.

- **Build checks use the current GitHub Actions runtime.** Checkout no
  longer reports the retired Node runtime during tests and releases.

- **Clearer docs for NixOS, River and Sway.** The README says NixOS users
  update through their flake, the install guide notes that River has no
  include line or checker, and the Studio guide's Sway notes are more
  precise. The flake's Home Manager check now runs as pure Nix assertions,
  and the screenshot setup notes regenerate their wallpapers reliably. (#49)

## 0.15.0 — 2026-11-03

Fresh screenshots everywhere. Cleaner main menu tiles.

### Improved

- **Cleaner main menu tiles.** The shortcut tiles are now flat by default,
  and every tile wears a faint geometric pattern of its own: a grid for the
  launcher, rising hills for wallpapers, a honeycomb for Studio and more.
  The Kufic calligraphy is still there if you liked it: turn on Studio →
  Bar → Main menu → _Kufic calligraphy_. Raised 3D and glass tiles are a
  choice away under _Tile surface_.

- **Fresh screenshots.** Most screenshots in the README and the guides
  were shot again, each on its own wallpaper, so they no longer blur together and the
  text is easy to read. The six Looks now sit in a neat grid in dark or light
  mode to match your page, Mandara Login shows both of its designs (Mandara
  and Midnight card) on bolder backdrops, and the sky widgets come together as
  one golden-hour sky dashboard.

## 0.14.0 — 2026-11-03

A Mandara Discord. Mandara on NixOS. Mandara now runs on Sway. Mandara now
runs on River Classic.

### New

- **A Mandara Discord.** Share your setup, ask for help and suggest ideas
  at [discord.gg/kPBaS2reQ3](https://discord.gg/kPBaS2reQ3). The link is
  also on the README.

- **Mandara on NixOS.** Mandara is now a Nix flake: try it with
  `nix run github:theHamdiz/mandara`, install it with
  `nix profile install`, or add it to your system flake and turn it on
  with `programs.mandara.enable = true;`. The NixOS module sets up what
  the installer does on other distributions (the lock screen's PAM
  service, polkit, desktop portals, fonts and the services Studio talks
  to), and `programs.mandara.greeter.enable` makes Mandara Login your
  login screen. A Home Manager module manages your settings and can start
  Mandara as a user service. Nix keeps Mandara updated, so Studio's
  updater steps aside and says so. See the
  [install guide](https://github.com/theHamdiz/mandara/blob/main/docs/install.md#nixos).
  Thanks for asking! ([#39](https://github.com/theHamdiz/mandara/issues/39))
- **Mandara now runs on Sway.** The bar shows each screen's workspaces
  (which are in use, which needs you, which is showing), the windows on
  them and the layout of the focused workspace, plus a badge while you're
  in a binding mode such as resize; clicking switches workspaces and
  moves windows. `mandara setup` adds one `include` line to the end of
  your sway config (starting your own copy of the system config if you
  have none) and keeps Mandara's colours, gaps, window rules, input,
  display and key settings in their own file. Where sway is installed,
  every line is checked with `sway --validate` first and a change sway
  rejects is rolled back; the Config doctor reads sway's own verdict on
  your config, and moving over from swaybar or swaybg is part of the
  usual takeover (#33).
- **Mandara now runs on River Classic.** River's tags work like MangoWM's:
  click to show one, right-click to add it to the view, middle-click to
  put the focused window on it too, with the tags in use and the urgent
  ones marked and the current mode shown. River's config is your own
  `init` program, so Mandara never touches it: it sends River its border
  colours, window rules, keyboard, mouse, touchpad and cursor settings and
  its keys over River's own protocol whenever the shell starts or a
  setting changes, leaving the keys your `init` maps alone. Add one line
  to `init` to start Mandara with River (Studio and the Config doctor show
  it). This is for River 0.3 (`river-classic`); River 0.4 moved window
  management out of River, and the Config doctor explains that if it finds
  it (#34).
- **A main menu rail with names.** Studio → Bar → Main menu → **Rail** now
  offers **Full**: every page and shortcut in the main menu's side rail
  shows its name beside its icon, and the open page is filled in the
  accent colour; the menu grows a little so the cards keep their size.
  **Compact**, the icon-only rail you know, stays the default.
  Contributed by Hedayatbakhshi (#41).
- **The installer can install your compositor.** When none of MangoWM,
  Niri, Hyprland or Umbriel is installed yet, `mandara install` lists the
  ones your distribution's own repositories carry and asks which one you'd
  like (it never adds a repository), installs it with its screen-sharing
  portal and hooks Mandara into it. Or name one: `mandara install
  --compositor niri` installs Niri first when it's missing. Thanks for the
  idea in #45.

### Improved

- **Ready for 1000 Hz displays.** A typical frame builds in 0.1 ms, and
  95% of frames finish inside the 1 ms a 1000 Hz display allows. The
  numbers and how to check them on your machine are in the performance
  docs.

- **A smaller Mandara.** The translations for all fifteen languages used
  to be built into Mandara itself. They now live in language packs next to
  it, so the program is 9.2 MB smaller (169 MB → 159 MB), which also makes
  this update's patch smaller. Packages and the release tarballs still
  include every language (the tarball stays about the same size, 69 →
  71 MB), so nothing changes when you install, and a language added later
  is a download of about 300 KB.
- **Languages download when you pick them.** Choose a language in Studio
  (or for the login screen, or as a plugin's own language) and Mandara
  fetches its pack if it's missing, checked against the release's
  signature, then switches over. The language's own card fills up as the
  download comes in ("Downloading Arabic… 180 KB"), from the right in
  right-to-left languages; it turns green with a check when it's done, or
  red with the reason and **Retry** if it can't finish (offline mode, no
  network), keeping everything in English, laid out left to right,
  meanwhile. The language panel in the bar does the same. Each pack
  belongs to exactly the version you run, and every update brings the new
  version's packs for the languages you use before it restarts the shell.
- **Update now shows the update as it happens.** In Studio → About, the
  update card fills with the real download (the patch or the full
  download), stays full while the update is applied and checked, then
  turns green with a check before the shell restarts, or red with the
  reason if it didn't install. With Reduce motion on, it changes without
  animation.
- **Switching languages is instant.** A language pack is read in place
  rather than parsed, so switching takes under a millisecond instead of
  about 5 ms, looking up a word is a little faster, and the shell uses
  about 2 MB less memory in another language.
- **Updates say how much smaller (or bigger) the new version is.** Studio
  → About and `mandara update` now show the size change next to the
  download size, for example "The new version is 9.2 MB smaller".
- **Long lists of choices line up neatly.** When a choice in Studio has
  more options than fit on one line (a plugin's language with sixteen
  languages, a hot corner's actions, a desktop widget's shapes, the login
  screen's languages), it no longer leaves one or two stragglers alone on
  a second line. The options now sit in tidy, equal rows of equal-width
  buttons that line up in columns, with a shorter last row centred under
  the others, and in Arabic and other right-to-left languages the first
  option starts on the right. Options that can't be picked right now,
  such as the screen recorder's, stay greyed out with the reason
  underneath. Short choices that fit on one line look exactly as before.
- **The main menu's shortcut tiles have character now.** Every tile on the
  Apps & tools, Look and Session pages wears its own faint ornament in its
  own shade of your theme's accent: the apps and tools get a word in
  Fatimid Kufic calligraphy (انطلق on the launcher, المندرة on Studio,
  لقطة on the screenshot tool…), and the look and session controls get
  Alexandrian geometry, from a mashrabiya screen on Lock and Corniche
  waves on Sleep to the Pharos sweeping its beams on Reload. They're
  engraved into the tile like etched glass, deepen gently under the
  pointer, keep every label at full readable contrast in light and dark
  themes, and follow right-to-left layouts. Studio → Bar → Main menu
  lets you make them yours: turn _Tile patterns_ off for plain tiles, pick
  a _Tile surface_ (Flat, 3D or see-through Glass) and give the tiles a
  _Tile shadow_.

### Fixed

- **The power menu no longer freezes a second display**: opened on a
  display of another size than your first one (by the right screen edge
  or the bar's Sessions button), the power menu waited for the wrong size,
  never appeared, and kept the keyboard and mouse, so the dock, launcher
  and bar stopped answering until you restarted the compositor. It now
  opens at the size of the display you're on. As a safety net, the
  launcher, power menu, wallpaper picker and password prompts now draw
  within a few frames whatever size they get, and one that still can't
  draw closes itself after two seconds and hands your keyboard and mouse
  back. Thanks for reporting it in #55.

- **Profiles & backup is smooth again**: the page used to re-check every
  setting against a freshly built default configuration each time it was
  drawn, so scrolling and hovering over it stuttered. That check now takes
  a fraction of a millisecond, and every edit you make in Studio is
  recorded for Undo much faster too. Thanks for reporting it in #51.

- **Mandara is on your PATH right after installing**: when `~/.local/bin`
  isn't on your PATH, the installer now offers to add it to your shell
  profiles (bash, zsh and fish) instead of only warning, so `mandara` works
  in the next terminal you open.

- **A mistyped compositor name no longer edits the wrong config**:
  `mandara msg compositor install-include` now stops on an unknown name
  instead of adding the include line to the running compositor's file.
  Closing the installer's prompt also counts as no answer.

- **Installing on a system whose package databases were never synced
  works**: instead of failing with "target not found" for every package,
  the installer notices the missing databases and, after asking, updates
  them the right way for your distribution (on Arch and CachyOS a full
  `sudo pacman -Syu`, never a partial upgrade; on Debian and Ubuntu
  `apt-get update`), then installs. Say no and it tells you what to run.
  Thanks for reporting it in #45.

### Under the hood

- **A leaner build.** Mandara no longer builds image formats it never
  opens (EXR, HDR, DDS, QOI, TGA, farbfeld, and an AVIF encoder nothing
  used), an unused date library and a second copy of a small folder
  helper: 18 fewer crates go into the shell. The `mandara` binary is
  3.1 MiB smaller (160.8 → 157.7 MiB), the release download 1.3 MiB
  smaller (66.2 → 65.0 MiB), and a clean release build took 1,037 s
  instead of 1,084 s on the same machine. Every image Mandara shows
  (PNG, JPEG, WebP, GIF, BMP, SVG, and TIFF, ICO and PNM previews) still
  opens.

## 0.13.0 — 2026-11-03

Mandara Studio wears the phoenix.

### Improved

- **Mandara Studio wears the phoenix.** Studio's app icon in your
  launcher, dock and app menus is now the new phoenix logo instead of the
  old shoreline mark. Installs that update themselves pick it up the next
  time the shell starts.

## 0.12.0 — 2026-11-03

A much better screen recorder.

### New

- **A much better screen recorder.** Recording now uses GPU Screen
  Recorder or wf-recorder when you have one installed (falling back to
  Mandara's own encoder), so you get MP4 and MKV files, H.264, HEVC or
  AV1, up to 120 fps and a resolution and quality of your choice, and
  sound too: turn on system sound, your microphone or both in Studio →
  Plugins → Screenshot (Mandara's own encoder records video only). Record
  the whole screen, a display you pick, an area or the focused window, with
  an optional countdown. While recording, the bar shows the time: click it
  to stop, right-click it to pause, resume or mute your microphone. The
  screenshot panel lists your recent recordings to play, show in the folder
  or move to the Trash. Studio → Plugins → Screenshot shows which recorders
  are installed and greys out what the one in use can't do, with the
  reason. Every action is a command you can put on a key, such as
  `record toggle` and `record pause-toggle`.

## 0.11.0 — 2026-11-03

A Modern style for the Power panel. The battery breathes while it charges.
No more CPU driver names in the Power panel.

### New

- **A Modern style for the Power panel.** Pick it in Studio → Power &
  idle (_Power panel style_) and the battery leads: a large charge ring
  with the percentage and its state inside, the time left right under it,
  health, capacity and chemistry at a glance, and a smooth graph of the
  last hours of charge. The power profiles become one simple Power saver /
  Balanced / Performance switch showing only the profiles your computer
  has, and the charge limit is a single switch that says when charging
  stops and resumes (shown only where it can really be changed). Voltage,
  cycles, temperature and the CPU driver wait in a _Details_ section that
  stays folded until you open it. The panel you know stays the default,
  as the Classic style. The design follows a suggestion in #26.
- **The battery breathes while it charges.** Plug in and the battery in
  the bar gently pulses until it stops charging, so you can tell at a
  glance that power is going in. It stays still with Reduce motion on, and
  you can turn it off in Studio → Power & idle (_Pulse the battery while
  charging_).

### Improved

- **No more CPU driver names in the Power panel.** The Power panel keeps
  its look, but no longer shows the CPU driver (`intel_pstate` and
  friends) in its header or under each power profile; each profile keeps
  its short description.

## 0.10.2 — 2026-11-03

Notifications joined to the bar, on more setups. No notification is cut
off on a short screen. Studio shows what's saved, even when it can't
apply. Better translations.

### Fixed

- **Notifications joined to the bar, on more setups.** With a bottom dock
  on one display only, bottom notifications on another display now join
  the bar there instead of staying floating cards (Studio no longer locks
  _Join the bar_ for them). Joined notifications also open on the display
  whose bar they're shaped for, rather than sometimes taking one
  display's shape on another. And on a narrow screen under a wide notch,
  notifications stay as floating cards instead of squeezing into a
  sliver.
- **No notification is cut off on a short screen.** When a screen is too
  short for as many notifications as you asked to see at once, Mandara
  shows the ones that fit and the rest wait their turn; before, the last
  ones could hang off the edge and time out unseen.
- **Studio shows what's saved, even when it can't apply.** A switch that
  doesn't work with your current setup (like _Join the bar_ under a
  floating bar) used to show as off although it was still on. It now
  shows its saved state, dimmed, and you can still turn it off.
- **Better translations.** In the bar designer, Russian _Move up_ and
  _Move down_ now read as actions, and the presets' description is a
  full sentence in Hindi, Urdu and Turkish. The Bengali note about the
  dock and notifications reads more naturally.

### Under the hood

- **Small wallpaper and font tidy-ups.** A tiled wallpaper in grayscale or
  16-bit colour is converted once instead of once per tile, scaling a
  whole picture in those formats skips a needless copy, and the Arabic
  font chain accepts exactly the fonts the rest of the text system does.
  The changelog check now also catches section headings Studio can't show.

## 0.10.1 — 2026-11-03

Smart updates work after skipping releases.

### Fixed

- **Smart updates work after skipping releases.** A release only carried a
  binary patch from the release right before it, so if you skipped one,
  updating fell back to the full ~70 MB download. Each release now carries
  patches from the five releases before it: updating from any of them is a
  ~5 MB download.

## 0.10.0 — 2026-11-03

A tidier layout designer, with search.

### Improved

- **A tidier layout designer, with search.** In Studio → Bar, the Left,
  Center and Right zones are now neat columns with their plugins stacked
  in order, and every plugin sits in an aligned grid underneath, grouped
  by category, with a search box that filters as you type. Plugins already
  on the bar show where they are. Click any plugin (or bar item) for a
  small menu to add it to a zone, move it up, down or across, or take it
  off, so dragging is no longer the only way. Thanks for the suggestion
  in #26!

## 0.9.0 — 2026-11-03

Notifications can join the bar. Pointing at a notification always pauses
it.

### New

- **Notifications can join the bar.** Turn on Studio → Notifications →
  **Join the bar** and new notifications drop out of the bar in a drawer of
  its own colour, curving into it, so the two read as one piece. It works
  with a top or bottom bar, notifications on the left, middle or right, and
  follows the bar when it hides. Floating pill bars keep the usual floating
  cards. Off by default.

### Fixed

- **Pointing at a notification always pauses it.** A notification that
  popped up right where the pointer had last left the notifications kept
  counting down while you pointed at it. Now it waits for you.

## 0.8.3 — 2026-11-03

Lighter wallpapers.

### Improved

- **Lighter wallpapers.** A wallpaper smaller than your screen, and the
  depth clock's mask, are now scaled up a row at a time instead of through
  a full-size working copy. On a 4K display, switching to a 2880 × 1620
  wallpaper peaks at 125 MiB instead of 202 MiB, and the start-up peak
  with a 1080p wallpaper and the depth clock drops from 205 to 170 MiB
  (147 to 116 MiB on a 1600 × 1000 display). The scaling is faster too:
  53 ms instead of 96 ms to bring a 1080p picture to 4K. The picture is
  pixel-for-pixel the same, and memory once settled, video memory and
  frame times are unchanged.

## 0.8.2 — 2026-11-03

The sidebar stays open at the screen edge. The session dock stays on its
edge.

### Fixed

- **The sidebar stays open at the screen edge.** With hover to open on,
  resting the pointer on the sidebar's outer edge no longer makes it close
  and reopen over and over. Its scrollbar sits there, and the sidebar took
  the pointer reaching the scrollbar for the pointer leaving.
- **The session dock stays on its edge.** While it springs open, the
  session dock no longer pulls away from the screen edge and leaves a gap;
  it stretches through the bounce instead.

## 0.8.1 — 2026-11-03

A lighter start.

### Improved

- **A lighter start.** Right after it starts, the shell now holds far less
  memory: 15 seconds in, 37–39 MiB instead of 111–123 MiB on a 4K display.
  Its start-up peak is 11 MiB lower, 30–37 MiB lower with a wallpaper,
  because fonts for other scripts load one face each until you see text in
  them, and a wallpaper is put on screen without full-size copies of
  itself. Memory once settled, video memory and frame times are unchanged.

## 0.8.0 — 2026-11-02

Side bars. Mandara speaks Persian, Korean, Urdu and Bengali. Swipe a
notification away. App icons share one shape.

### New

- **Side bars.** A slim bar of icons and pills on the left and right
  edges, holding any plugins you like in three groups; their panels pour
  out sideways. By default they join the top bar into one frame with
  curved corners, or they float apart as glass pills, an island or a slab.
  Pin each one, or let it slide away until your pointer touches its edge,
  and style them to your heart's content: width, item size and style,
  corners, glass, rim light, an accent colour per side and more. Turn them
  on in Studio → Bar → Side bars (or `mandara msg side-bars on`). While
  they're on they take over the widget sidebar's edge; your sidebar comes
  back just as you left it when you turn them off.
- **Mandara speaks Persian, Korean, Urdu and Bengali.** The whole
  interface, Studio and the login screen, with Persian and Urdu laid out
  right to left. Pick yours in Studio → General → Language, or leave it on
  System to follow your desktop.
- **Swipe a notification away.** Drag a notification card sideways and let
  go: it leaves the screen but stays in the notification center. The × still
  dismisses it for good. ([#24](https://github.com/theHamdiz/mandara/issues/24))

### Improved

- **App icons share one shape.** Every app icon in the launcher (all three
  looks), the dock and its Applications drawer now sits on the same
  squircle, so icons drawn as squares, circles or free shapes read as one
  set. Prefer circles, or each icon as its theme draws it? Studio →
  Launcher → App icon shape.
- **Tidier Launcher and Displays pages in Studio.** The launcher looks are
  now three cards of exactly the same size, followed by placement, the
  launcher button, search & results, behaviour and your apps, in that
  order. Displays shows the arrangement with a card per display (so a
  switched-off display is easy to pick again), the selected display's
  settings in neat aligned rows, which displays show each part of the
  shell, and your profiles as equal cards with Apply and Delete.
- **Desktop widgets page, redone.** The preview and your placed widgets
  sit side by side at the top, the selected widget's settings come in
  tidy cards (Style, Place, Look, Shape and frame, Content), and the
  Add a widget gallery is an even grid of tiles that are all the same size.
- **A proper font picker.** Font settings open a floating list next to the
  button instead of stretching the whole row: search right away, move with
  the arrow keys, Page Up / Page Down, Home and End, pick with Enter, and
  close with Esc or a click anywhere else.
- **Studio uses big screens.** On wide windows pages grow wider, card grids
  gain columns, settings sit in two columns, and the plugin store's
  category chips spread across the width; on narrow windows the chips
  become a strip you can scroll or drag.
- **A new logo.** Mandara's logo is now a phoenix rising from a
  Mediterranean wave, in violet, cyan and silver, and the launcher button
  in the bar shows it in colour. Prefer another icon? Pick one in Studio →
  Launcher → Button icon. ([#23](https://github.com/theHamdiz/mandara/issues/23))
- **A tidier widget gallery.** Look-alike widgets now share one tile in
  Studio → Desktop widgets: the clocks are Stacked, Headline, Day block,
  Analog, Digital, Progress, Greeting and Text (plus the depth clock), and
  the monitors are System monitor and Thermals. Pick a look from the
  widget's new **Style** row, with a small preview of each; the widget
  stays where it is and keeps your colours and font. Widgets you already
  placed keep their exact look. ([#23](https://github.com/theHamdiz/mandara/issues/23))
- **Less memory from the start.** Every surface the shell opens (the bar,
  the dock, the invisible strips that reserve the bar's space, popovers,
  the launcher) used to compile its own copy of the drawing shaders. They
  are built once now and shared. Measured right after start: about
  1.4 MiB less of the shell's own memory with the default setup on a 4K
  test session, and 4 MiB less (36.4 → 32.4 MiB) in the demo desktop with
  the dock. Windows that open later skip that work too.

### Fixed

- **Floating panels drag smoothly.** A panel popped out onto the desktop
  now follows your pointer exactly, frame by frame, wherever you drag it.
  Before, it only moved once the pointer had slipped off its grab strip,
  so it stuck and jumped, and letting go over the card often didn't save
  where you put it. You can grab it by its whole top strip or its edges
  (never the panel's own buttons), a plain click never nudges it, and its
  place is saved once, when you let go.
- **Wi-Fi switched off no longer says "Connecting…".** With Wi-Fi off and a
  container or virtual-machine network up, the Network card claimed it was
  connecting. It now reads "Wi-Fi is off".
  ([#24](https://github.com/theHamdiz/mandara/issues/24))
- **Notifications don't get stuck after a click.** Clicking a notification
  usually brings its app forward, and the card thought the pointer was still
  on it, so its countdown froze until you pressed ×. It now carries on as
  soon as the pointer is gone.
  ([#24](https://github.com/theHamdiz/mandara/issues/24))
- **The Screenshot panel gets out of the way at once.** Clicking Region,
  Window, Screen or Record region in the bar's Screenshot panel used to
  fold the panel away slowly, so it lingered on screen and could end up in
  the shot. It now disappears instantly, and the capture waits until it's
  gone.
- **A region selection never gets stuck.** Letting go of the mouse over the
  capture toolbar or past the edge of the screen left the selection stuck,
  and the next click didn't capture. The drag now always ends where you
  let go.
- **Japanese and Chinese stay sans-serif.** Semibold Japanese and Chinese
  text (headings, the selected row) no longer switches to a serif font, and
  Japanese characters use their Japanese forms even when your system
  language is something else.

## 0.7.0 — 2026-11-02

Shortcuts cheatsheet. Task progress. Eye breaks. Presentation mode.

### New

Twelve new plugins. They all ship switched off: turn on the ones you want
in Studio → Plugins, where a new **For developers** shelf collects the
developer tools.

- **Shortcuts cheatsheet.** Every keyboard shortcut, Mandara's and your
  compositor's, in one searchable sheet. Bind
  `mandara msg keybinds toggle` to a key of your choice.
- **Task progress.** Scripts, long builds and AI agents can put a progress
  ring in the bar (`mandara msg progress set build 40%`), with a
  notification when the task is done or fails.
- **Eye breaks.** Gentle 20-20-20 reminders that count only the time you're
  actually at the computer and wait while a game or video is fullscreen.
- **Presentation mode.** One switch for talks and screen sharing: do not
  disturb, keep the screen awake and hide the desktop widgets. Turning it
  off puts everything back the way it was, even if the shell restarted in
  between. It can also switch itself on while you share your screen.
- **Share to phone.** Send clipboard text, a screenshot or a file to your
  phone: scan the QR code and it downloads over your own network, once.
- **Tailscale.** Your tailnet at a glance: peers, direct or relayed
  connections, exit nodes, and connect or disconnect.
- **Uptime monitor.** Watches your sites and services and lets you know
  when one goes down or comes back.
- **Local AI.** See which Ollama models are loaded and how much GPU memory
  they use, and unload them before you start a game.
- **Listening ports.** Which apps listen on which ports and who can reach
  them; open one in the browser or end the app.
- **Git repositories.** Uncommitted changes and unpushed commits across
  your projects, with a terminal one click away.
- **CI status.** GitHub Actions runs of your repositories in the bar, with
  a notification when a run finishes.
- **Crash reports.** Apps that crashed this week, with the report to copy
  and a debugger one click away.

- **Pin a panel, or pop it out.** Point at any open panel and a small tab
  appears with two buttons. **Pin** keeps the panel open while you click
  around and work in other windows. **Pop out** lifts it off the bar into a
  floating card you can drag anywhere and keep beside your work, as many as
  you like. Floating cards come back where you left them after a restart
  (Studio → Bar → Drop-down panels). Also `mandara msg panel pin|float|dock`.
- **Jannah.** A gentle daily reminder of Jannah: a verse or hadith, its
  meaning and one good step for today, in the bar, the sidebar or on the
  desktop. Switched off by default; turn it on in Studio → Plugins.

- **Qur'an** and **Hadith**. Two companion plugins: a Qur'an reader with
  recitation, and a library of the hadith collections. Both are switched off
  by default and download their content only when you turn them on.

- **Mandara speaks Bahasa Indonesia.** The whole interface, Studio and the
  login screen are translated, and dates follow Indonesian conventions.
  Pick it in Studio → General → Language, or let Mandara follow your
  system language.
- **Many more quotes for the Quote widget, all real.** When you haven't
  written your own, the desktop Quote widget now picks from 152 sayings
  instead of six,
  from Ibn Khaldun, al-Mutanabbi and Gibran to Confucius, Seneca, Bashō,
  Tagore, Rumi, Marie Curie, Achebe and Frida Kahlo, plus a few proverbs.
  Every one was checked against its source, so no made-up "famous quotes".
  The card names the work under the author when it fits ("Seneca, On
  Providence"), and each quote is translated into all of Mandara's
  languages, in the author's own words where the original exists.

- **Hide the slider handle.** Prefer a plain fill? Set Themes → Style →
  **Slider handle** to _None_ and sliders show just their rounded fill, with
  no handle line. ([#20](https://github.com/theHamdiz/mandara/issues/20))

- **Launcher looks.** Studio → Launcher has a new **Launcher looks** picker
  with three ready-made looks, one click each: **Classic** (the list
  launcher you know, still the default), **Grid** (every app as a large
  icon with category chips; arrows move in all four directions and the
  tiles glide into place as you type) and **Beacon** (a centred glass
  search bar in the style of macOS Spotlight, with Apps, Files, Actions
  and Clipboard buttons beside it and your results grouped under it). You
  can still change any setting afterwards. Scripts can switch too:
  `mandara msg launcher look grid`. The launcher now also frees every icon
  it loaded when it closes.

### Fixed

- **Sliders keep up with your pointer.** Dragging a slider in Studio, such
  as Bar → Height or Notch width, used to trail behind the pointer: every
  tiny move rewrote the whole configuration, and the bar's height made the
  compositor re-tile all your windows, Studio's own included, on every
  step. The handle and its value now follow the pointer on the very next
  frame, the setting is applied at most once a frame, and windows move
  once, when the slider rests. Compositor gaps and borders are rewritten
  once the slider rests too. ([#20](https://github.com/theHamdiz/mandara/issues/20))
- **Bar groups never overlap.** A long window title could run underneath
  the clock in the middle of the bar. Each group now gets the room up to
  its neighbour, a long title ends in an ellipsis there, and on a very
  narrow bar the items nearest the middle make way first. This works in
  every bar style and on every edge. ([#21](https://github.com/theHamdiz/mandara/issues/21))
- **Workspace numbers stay centred.** When an app's icon couldn't be drawn,
  its workspace pill kept an empty space for it and the number sat off to
  one side. A broken icon now falls back to the app's coloured letter, so
  the pill always shows what it made room for. ([#20](https://github.com/theHamdiz/mandara/issues/20))
- **The depth model's download shows its progress.** Studio → Wallpaper
  (and the Wallpaper depth plugin's settings) now shows a live progress bar
  while the depth model downloads, an error with **Retry** if it fails, and
  **Installed** once it's there, with a button to start using it. Before,
  the Download button gave no sign of anything happening.
- **Two monitors, one panel.** Clicking something in the bar opened its
  panel on every monitor's bar at once, and the sidebar slid in on every
  screen. A panel and the sidebar now open only on the monitor you used
  (a shortcut or command opens them on the monitor you're on).
  ([#22](https://github.com/theHamdiz/mandara/issues/22))
- **Desktop widgets per monitor.** Right-click a widget in edit mode and
  pick **Only on this display**, so each screen keeps its own widgets.
  Studio → Desktop widgets → Displays now lists every connected monitor,
  not just the ones in a saved display profile.
  ([#22](https://github.com/theHamdiz/mandara/issues/22))
- **The login screen stays on one monitor.** With two monitors, the
  login screen was stretched across both. It now shows on one, and
  updating Mandara moves an existing login screen over too.
  ([#22](https://github.com/theHamdiz/mandara/issues/22))
- **Filter chips scroll with any mouse.** The clipboard's categories, the
  to-do lists, the note topics and the dock's app categories now scroll
  sideways with a normal mouse wheel, can be grabbed and dragged, and show
  arrows when there are more chips off to the side.

### Improved

- **Sliders have a new look.** Every slider, in Studio and in the shell's
  panels and sidebar, now has a rounded fill, a slim upright handle with a
  small gap on each side, a softer track with a dot at its end, and a
  little spring when you press it. Studio's sliders show their value in a
  bubble above the handle while you drag. ([#20](https://github.com/theHamdiz/mandara/issues/20))
- **A quicker start.** Loading the built-in plugins at startup now takes a
  fraction of the memory work it did (under half a megabyte instead of
  about 16 MB), so the shell is ready a little sooner.
- **A roomier clipboard.** Each entry's buttons appear when you point at
  it, so code, links and text use the whole width of the row. Pinned and
  collected entries keep a small mark. Code previews are only as tall as
  the code, and short snippets read "1 line".

## 0.6.0 — 2026-11-02

Rounded screen corners are on by default.

### Improved

- **Rounded screen corners are on by default.** New setups round all four
  corners of every display, and the edge-frame bar's outer corners round
  with them. If you set Mandara up before this release, turn them on in
  Studio → Sidebars & hover → **Screen corners**; the **Radius** slider is
  next to the switch. ([#19](https://github.com/theHamdiz/mandara/issues/19))

## 0.5.2 — 2026-11-01

The launcher and Alt+Tab open on the right display. Choose the displays
for the launcher and pop-ups.

### Fixed

- **The launcher and Alt+Tab open on the right display.** With more than
  one monitor on Niri, the launcher, the window switcher and the password
  and pairing prompts always opened on the same monitor, whichever one
  Niri listed first, instead of the one you were on. They now follow your
  focus on Niri, as they already did on MangoWM, Hyprland and Umbriel.
  ([#18](https://github.com/theHamdiz/mandara/issues/18))

### New

- **Choose the displays for the launcher and pop-ups.** Displays → Shell
  on each display has a new **Launcher & pop-ups** row for the launcher,
  Alt+Tab, the app installer and the password and pairing prompts. Until you
  set it, it follows **On-screen displays**, so if those show only on your
  main display, the launcher and Alt+Tab now open there too. Choose **All**
  to have them open on whichever display you're on.

## 0.5.1 — 2026-11-01

A missing wallpaper file no longer spins the shell. Big wallpapers switch
with far less memory.

### Fixed

- **A missing wallpaper file no longer spins the shell.** If your
  wallpaper was deleted or moved, Mandara kept trying to load it in a tight
  loop, filling the log and, over time, crashing. It now tries again every
  30 seconds and stays idle in between.

### Improved

- **Big wallpapers switch with far less memory.** Switching to an 8K
  picture used to need about 770 MB for a moment; it now needs about
  300 MB, and a 4K switch needs no extra memory at all. The picture is
  decoded once for everything that uses it (the desktop, the frosted
  menu, the depth effect and the theme colours), and large shrinks no
  longer go through a huge temporary buffer.

## 0.5.0 — 2026-11-01

Umbriel joins MangoWM, Niri and Hyprland; a config doctor that asks your
compositor what's wrong and helps you fix it; desktop widgets as plugins,
with dozens of new widgets and shapes; a depth effect that can use a small
model; a richer clipboard, calendar, bar and wallpaper page; Alt+V for the
clipboard and Print for screenshots.

### New

- **Config doctor: your compositor checks your config.** Mandara asks
  MangoWM, Niri, Hyprland or Umbriel itself whether your config is fine,
  using its own checker on every file your config includes, and explains
  each problem in plain words: where it is, whether it's in your files or
  Mandara's, and what's wrong (an option a compositor update removed or
  renamed, a typo, a broken line, a duplicate keybind, a missing file).
  Studio → Compositor → Config doctor opens the line in your editor,
  comments it out or removes it — always with a backup, checked again and
  undone by itself if it made things worse — and regenerates Mandara's own
  file, leaving out anything your compositor version doesn't support. It
  runs with `mandara setup`, whenever Mandara rewrites its file, and once
  at start-up after your config or compositor changed, with one
  notification for new problems (and _Remind me later_). In a terminal:
  `mandara setup --check` and `mandara setup --fix <id>=comment`.
- **Desktop widgets take any shape.** Every desktop widget can now sit
  on a circle, a squircle, a scalloped cookie, a flower, a pentagon, a
  slanted card, chamfered corners or torn paper, with an outline, a soft
  or hard shadow in any direction, a header line and a frame: a classic
  window, washi tape or a polaroid. Turn and mirror any widget too.
  Studio → Desktop widgets → Shape and frame has them all; widgets you
  already have look exactly as before.
- **Nine new clock faces.** A stacked card clock, the time in a shape
  (that can turn a little every minute), dot-matrix and pixel digits (with
  Eastern Arabic digits drawn dot by dot), a digit in each box with a week
  strip, a slanted HUD clock with the part of the day and the moon, hands
  over giant numerals, an orbit clock, and text lines you write yourself
  from placeholders like `{weekday}` and `{HH}:{mm}`. The analog clock
  gains scalloped and flower dials, dots or numbers, blade hands, a
  seconds dot and the date in a bubble. The greeting clock takes your own
  greetings and a second line.
- **Day, week, month and year progress** as a ring, a wavy ring, a bar or
  a year of dots, with how much time is left.
- **Productivity on the desktop.** A to-do list you tick right on the
  desktop, a sticky note from Notes (pastel, white or your colour, ruled,
  squared or dotted), the focus timer you start and pause with a click, a
  quote card with sayings that change every day (or your own), and your
  notes as tabs along a screen edge. `mandara msg desktop widgets press`
  does what any click on a widget does.
- **Calendars painted on the desktop.** A month with today marked by
  the shape you like, this week on one row, what's coming up with date
  chips, and a big date tile, with your calendar's events.
- **The sky on your desktop.** The sun on its arc from sunrise to sunset
  (the moon walks it at night), tonight's moon and how much of it is lit,
  and a globe lit where the sun is right now with your place and the moon
  over it. Worked out from your location, nothing fetched.
- **More weather layouts:** a friendly sentence about the sky (or your
  own words for each kind of weather), a round disc with a dotted ring,
  and the next hours as a temperature curve.
- **You and your shortcuts on the desktop.** A profile card with your
  picture in any shape, launch tiles for apps, folders and links, quick
  toggles (Wi-Fi, Bluetooth, do not disturb, night light, keep awake, dark
  mode, mute) that change shape when on, volume and brightness sliders you
  click or scroll, and your theme's palette (click a swatch to copy it).
- **A little fun.** A desk cat that breathes, blinks, sleeps at night,
  bobs along to music and purrs when you click it; soap bubbles; a photo
  frame that shows pictures from a folder (a polaroid if you like); any
  picture as a cut-out sticker; and washi tape to stick on things.
- **What plays, painted six ways.** The cover on a turning record, a
  pocket player with an LCD and buttons, the cover cut to a new shape for
  every track, a tall side pill, a halftone (or one-bit) cover, and synced
  lyrics with the current line lit. They show only while a player is
  loaded, and move only while music plays and you can see the desktop.
- **An LED meter visualizer**, and the system monitor as segmented
  meters, tall bars, thermal arcs for temperatures and the fan, or ring
  gauges that are wavy or dotted and start wherever you like. Meters,
  bars and arcs turn amber, then coral, only when a reading needs you: a
  busy processor or a hot GPU when high, the battery when it runs low.
- **Information on the desktop:** a machine card (like a terminal fetch,
  in rows or as tiles), screen time with the last days and your top apps,
  the next prayer in a ring of the day or a list, a search field that
  opens the launcher, and an "at a glance" line with the date, the
  weather and the one thing worth knowing now.
- **Your GitHub year, exchange rates, AI usage and games.** A GitHub
  contribution calendar with your streak, exchange rates for the
  currencies you pick, Claude Code's tokens today and this week (from its
  logs on your computer, with an optional weekly budget) and your Steam
  games as covers you click to play. The GitHub and rates widgets only go
  online once you switch that on in Studio, ask rarely, keep their answer
  for the next start, and never ask while the desktop is covered.
- `mandara msg diagnostics frames` now also reports what the desktop
  widgets' live frames cost (`desktop_live_ms`).
- **Mandara now runs on Umbriel.** Umbriel joins MangoWM, Niri and
  Hyprland as a first-class compositor. The bar shows each screen's
  workspaces, the active workspace's own layout (click it to cycle
  scrolling, dwindle, master and stacking) and your keybind submap.
  `mandara setup` adds one optional include to
  `~/.config/umbriel/config.toml` and writes your binds, window rules,
  border colours, gaps, input and display settings to Mandara's own file;
  Studio's Compositor page gets an Umbriel tab, and old launcher binds or
  a second bar in your Umbriel config are found and retired like on the
  other compositors. Values you set in your own `config.toml` still win.
- **More ways to shape the bar.** Give every bar item a capsule of its
  own (in any bar style) in a soft wash, a card tone or an accent tint,
  with an optional outline and a strength slider. Pick the bar's text
  weight, switch off the hover highlight, and keep extra space between the
  bar and your windows. Studio → Bar has them all.
- **Empty bar space does more.** Besides right-click, a middle click can
  run any hot-corner action (launcher, overview, sidebar, a command…) and
  scrolling can switch workspaces or change the volume.
- **Bar items show what you want.** Workspace pills can show numbers,
  short names or dots, with or without app icons, and hide empty
  workspaces. The active window can show its app, its title or both, up to
  a width you choose. Volume, battery and the media track can show just
  their icons, and the media item can hide while paused.
- **`mandara msg bar hide`, `bar show` and `bar toggle`** put the bar away
  and give its space to your windows until you bring it back (touch the
  edge to peek at it).
- **Your clipboard sorts itself.** Everything you copy is recognised as
  you copy it: plain text, links, Markdown, code (with its language),
  CSS, colours (hex, `rgb()`, `hsl()`, `oklch()` and friends),
  screenshots and other images, or files from your file manager. The
  panel shows each one the way it looks best: a swatch next to a colour,
  tinted code in a monospace font, rendered Markdown, a thumbnail for
  images, a file's icon, name and folder, and a link's site.
- **Filter chips and collections in the clipboard.** Chips above the list
  narrow it to one kind, your pins or a collection, and the search box
  looks through text, kinds, languages, sites and collection names. Make
  collections for anything you want to keep together (a palette, your
  snippets, links for later): the folder button on an entry adds it, a
  right-click on a collection's chip renames it, and collected entries
  survive clears just like pinned ones. Studio → Plugins → Clipboard
  turns the chips off, sets how many lines of code and Markdown a row
  previews and how many collected entries are kept, and every panel action
  has a `mandara msg clipboard …` command too.
- **More desktop widgets.** An analog clock (with an optional sweeping
  seconds hand), the weather with the days ahead, a world clock for the
  cities you care about, a countdown to a date that matters, and system
  gauges: ring meters for CPU, GPU, memory, disk and battery.
- **Every widget can sit on a plate.** Give any widget a frosted glass or
  solid plate behind it, with its own opacity, corners and padding, so it
  reads over any wallpaper. Widgets also gained an alignment setting and
  a strength slider for their shadow or glow.
- **Your numerals, your calendar, your language.** Every widget that shows
  numbers or dates now lets you pick Western or Eastern Arabic digits (or
  follow the language), the Gregorian or Hijri calendar, both, or no date,
  and the language it writes day and month names in. The depth clock's
  date pill follows these too. Widgets you already have look exactly as
  before.
- **Desktop widgets are plugins now.** Clocks, the system monitor,
  decorations, visualizers, the now-playing and calendar cards, weather,
  world clock and countdown each come from their own plugin in Studio →
  Plugins (Desktop widgets). Turn one off and its widgets step aside until
  you turn it back on. Plugin authors can add their own desktop widgets
  too (see PLUGINS.md); the moon phase example now has one.
- **A font for all your widgets.** Typography → Desktop widgets now sets
  the font every widget uses, and any widget can pick its own family from
  the same searchable font list.
- **Your wallpaper greets you in Studio.** Studio → Wallpaper now opens on
  the wallpaper on your desktop, shown large at its own shape with its
  name, size, folder and colours, plus quick buttons to change or open the
  folder, pick one at random and share it with the login screen. Below it
  are all the other wallpapers in your folder: click one (or move with the
  arrow keys and press Enter) to switch, filter them by name, and add any
  of them to a slideshow playlist. Even folders with thousands of
  pictures stay quick.
- **A much richer slideshow.** The new Slideshow tab has a big on / off
  switch, the time of the next change, Previous and Next buttons, one-click
  intervals from 5 minutes to a day (or type your own, like `90m` or
  `2h`), and four orders: shuffle (every wallpaper once before any
  repeats), random, by name and newest first. It can use your wallpaper
  folder, another folder with all its sub-folders, separate folders for
  the light and dark theme, or a playlist you pick. It can change at
  login, only between certain hours, pause during fullscreen apps, on
  battery or while locked, use its own transition, and give each display
  its own wallpaper. Every option is also a `mandara msg wallpaper
  slideshow …` command.
- **A sharper depth clock, if you want it.** The part of your wallpaper
  drawn over the desktop clock now comes from its own built-in plugin,
  _Wallpaper depth_, with two modes in Studio → Wallpaper: _Hand-tuned_
  (what you had, no download) or _Model_, a small depth model (27 MB,
  downloaded once when you pick it) that sees what is near and far in the
  picture. It cuts out antlers, skylines and ridges cleanly, and lets you
  slide the clock deeper into the scene or nearer. It runs once per
  wallpaper at the lowest priority in a separate helper that exits right
  after, so the shell itself uses no extra memory.
- **Place the clock for you.** _Place the clock_ (or `mandara msg depth
  place-clock`) moves the desktop clock to where the wallpaper's subject
  rises into it.

### Fixed

- **No more "Key binding conflict" warning on MangoWM.** MangoWM treats
  Play and Pause (and any two names for one key) as the same key, so a
  Mandara shortcut could clash with one you already had. Mandara now
  checks your keys the way MangoWM does, including your keyboard layouts
  and key modes, and leaves yours alone. Niri and Hyprland get the same
  care for keys with two names, like Page Up and Prior.
- **Arabic on desktop widgets stays joined.** Widgets that space out their
  letters (headers, captions, the countdown) no longer pull Arabic words
  apart; spacing now applies only to scripts whose letters stand alone.
- **The volume slider changes what you hear, even with Easy Effects.**
  Easy Effects puts its own output in front of your speakers, and that
  output ignores volume, so the slider in the main menu, the Sound panel,
  your volume keys and the on-screen display moved nothing. They now follow
  the device your sound really plays on.
- **The main menu's side rail sits exactly in the middle**, with the same
  space above it as below.
- **A calm login screen preview in Studio.** The preview no longer drifts
  or judders: it shows your wallpaper standing still and only moves when
  you try something out or change a setting.

### Improved

- **Alt+V opens the clipboard, and Print takes screenshots.** Alt+V joins
  Super+Shift+V for the clipboard; Print captures the screen, Alt+Print the
  focused window and Ctrl+Print opens the snipping tool. Keys you already
  use for something else stay yours. Change any of them in Studio →
  Keyboard shortcuts (the Clipboard and Screenshot chips add new ones).

- **New artwork for the new plugins.** The depth effect and every desktop
  widget plugin have their own logo and a painted store cover in the
  Corniche, Twilight and Obsidian palettes.

- **The date stays readable over a depth wallpaper.** The clock's digits can
  still tuck behind the wallpaper's subject, but the date line now comes to
  the front as soon as anything covers it, and _Place the clock_ aims for a
  lighter overlap so no digit disappears.

- **Sidebars fit the bar like puzzle pieces.** A flush sidebar now uses
  the bar's own material and meets it with the same curved joins in every
  style: it merges into the notch, hangs from the edge frame, carries the
  hairline's accent line down its edge and continues a side bar's strip,
  with clean curves into the screen edges.
- **The main menu's glass always shows your wallpaper.** Until its frosted
  copy is ready (or when there is no wallpaper to frost) the menu stays
  solid instead of letting desktop widgets show through.
- **A calendar worth opening.** The clock's drop-down is redesigned: the
  time sits on a glass hero beside a page-a-day tile, and the month below
  slides from page to page with the arrows, **Today**, the scroll wheel or
  the keyboard (arrows, Page Up / Down, Home). Click any day to see its
  events; today lists what's coming up and marks the one happening now.
  Weekends and the neighbouring months' days are set apart, each calendar
  keeps its own dot colour, and the panel no longer cuts off its agenda.
  New in Studio → Date, time & location: Hijri dates, Eastern Arabic
  numerals and your weekend days (all off or automatic, so your calendar
  looks as before until you turn them on). Scripts get `calendar goto` and
  `calendar day`.

- **Arranging widgets is smooth now.** Dragging a widget in Studio's
  preview or on the desktop follows your pointer at your display's full
  frame rate: the widget slides as it is and is painted once where you
  drop it, sliders apply at most once per frame, and a widget behind the
  wallpaper's subject no longer makes the subject redraw on every move.
  Studio also stopped quietly reloading the wallpaper preview over and
  over when its path started with `~`, and the preview now uses the same
  fonts as your desktop.

- **A tidier Wallpaper page.** Its settings are now in tabs: Wallpaper,
  Slideshow, Fit & effects (fill, transitions, light and dark wallpapers,
  video and depth), and Generator and Online when those plugins are on.
  The wallpaper generator no longer sits at the top of the page.
  `mandara studio wallpaper --tab slideshow` opens a tab directly.
- **The slideshow costs nothing while it's off.** It used to check a timer
  every 30 seconds even when switched off; now it only wakes when a change
  is due.

- **"My masks only" is gone.** Your own masks still win over anything
  Mandara finds; if you had the subject mask switched off, the depth
  effect stays off.
- **Fresh screenshots everywhere.** The README has a new Desktop widgets
  section, and the guides show today's Studio pages, the new plugin
  covers, the main menu, the clipboard with its kinds and collections, the
  notch bar with a sidebar fitted to it and the depth clock.
- **A shorter README and a real documentation folder.** The front page on
  GitHub is now a quick tour with a few screenshots and the install
  command. Everything else moved, word for word, into the `docs` folder:
  one page per topic (install, usage, your desktop, dock and launcher,
  wallpapers, plugins, Studio and more), with an index to start from.
- **Back-to-back releases no longer trip over each other.** A release that
  waited behind another one used to fail when it tried to save its version
  bump. It now starts from the latest code, so both go through.

### Under the hood

- **Plugin art takes less space.** Built-in plugin icons are now embedded as
  lossless WebP: the same pixels, about a fifth fewer bytes, so 58 plugins
  with their new artwork still fit the old size budget.

- **Fresher, leaner building blocks.** Mandara's libraries are updated to
  their latest versions (including the engine that runs plugins), and
  parts of them it never used are switched off, so the shell links fewer
  duplicate libraries.

## 0.4.0 — 2026-11-01

A new main menu, a Notch bar that hangs from the top edge, your wallpaper
on the login and lock screens (which now share one design), a far more
customisable login screen with ready-made looks, plus fixes for night
light, media keys, album art, the process list and logging out.

### New

- **A new main menu.** Right-clicking empty bar space opens a control
  centre: your profile, what's playing, the time and weather, quick
  toggles and a volume slider on its home page, then pages for apps and
  tools, themes and your session (Lock, Log out, Sleep, Restart, Shut
  down). A rail down its side jumps to the sound, network, Bluetooth,
  system monitor, weather, calendar and notification panels, and to
  Studio. It's frosted glass over your wallpaper with solid cards on top;
  Studio → Bar → Main menu sets how see-through it is, or makes it solid.
- **Choose what right-clicking the bar opens.** Studio → Bar → "Right-click
  on empty bar space" picks the bar's main menu or the desktop's menu.
- **A Notch bar.** A new bar style that hangs from the top edge, narrower
  than the screen, with curved shoulders where it meets the edge and
  rounded corners below; panels pour out of it. Pick "Notch" in Studio →
  Bar → Presets for the full look, or set the style yourself and tune its
  width (Studio → Bar → Notch width).
- **Group capsules.** Each group of bar items can sit on a soft capsule of
  its own (Studio → Bar → Group capsules), on the edge frame, the hairline
  and the notch.
- **Design the login screen your way.** Mandara Login can now put the
  sign-in on a card (size, padding, corners, fill, border, a back button and
  the session picker inside it), show your picture without a frame, put the
  sign-in button beside the field, give the focused field an accent border,
  hide what you type as varied shapes instead of dots, use a full-width
  session field and outlined power buttons, show a logo, and offer a colour
  scheme switcher people can use right on the login screen.
- **Ready-made login looks.** Studio → Login screen → Looks applies a whole
  design in one click: Mandara's own, or "Midnight card", a quiet clock over
  one outlined card in midnight navy and citrine. Change anything after.
- **Pick fonts from a list.** Every font setting is now a searchable list of
  the fonts on your system, each shown in its own face. You can also type a
  name you haven't installed yet. Typography has new per-surface fonts too:
  the bar, panels and plugins, desktop widgets, the lock screen and its
  clock, and Studio itself, each following the interface font until you
  pick one. The login screen has its own text font as well.
- **A new theme, Night Citrine.** Deep midnight navy with pale citrine, soft
  lavender and mint, for the shell and the login screen.
- **Your wallpaper on the login screen.** Mandara Login now shows the
  wallpaper of whoever is picked, and switches as you pick someone else.
  Your session shares a copy for it (Studio → Wallpaper → "Show on the
  login screen", on by default; Studio → Login screen → "Each person's own
  wallpaper" turns it off for everyone). People without one see the usual
  backdrop. Apply your login screen settings once in Studio after
  updating, so the shared folder is created.
- **A settings button on the weather card.** The weather card in the bar
  panel and the sidebar has a button in its corner that opens Studio on
  every weather setting.

### Improved

- **A calmer Login screen page in Studio.** The preview sits beside what
  you do with it (apply, full screen, and "Try it" buttons that play the
  entrance, typing, a wrong password or a sign-in), so the settings get
  most of the page. One slim row of tabs follows the way you work: looks,
  layout, background, clock, sign-in, session, theme, motion, and the login
  manager last. Settings that depend on another one appear only when it's
  on (the card's size and colours once the card is on, the video options
  only for a video backdrop), and the logo and the colour scheme switcher
  have their own on/off switch. The preview also shows your real
  wallpaper, the same one the login screen gets.
- **The sound spectrum moves to the app that's playing.** In the sound
  panel the live bars now sit under the app actually playing, such as
  Spotify, instead of under the output, which with EasyEffects showed them
  under EasyEffects. With nothing playing they stay under the output.
- **The weather panel fits what it shows,** without the empty space at its
  bottom.

- **The login and lock screens look like one screen.** Both now have the
  date over a bold clock, your picture and name a little below the middle,
  and a wider password field, in the same proportions on every screen size.
  The lock screen also blurs and darkens your wallpaper much less, so you
  can actually see it. If you changed those settings yourself, they stay.

### Fixed

- **Night light works on Intel laptops.** Some graphics chips, Intel ones
  among them, use colour tables larger than Mandara expected, and Mandara
  sent a shortened table the compositor refused, so the screen never
  warmed. It now sends the full table.
- **Media keys work.** Play/pause, next and previous (often F4–F6 on
  laptops) and the microphone mute key now control your music, and the
  laptop brightness keys work on installs from before they were added.
  Keys your own compositor config binds are left alone.
- **Album art shows up.** Covers from players such as Spotify were saved
  without a file extension, so they never loaded. They're now saved and
  read properly, and images are recognised by their contents everywhere.
- **"All processes" opens the process list.** The link in the system
  monitor did nothing, because the process list is switched off on new
  installs. It now switches it on and opens it.

- **Log out works on MangoWM.** The power menu's Log out button (the dock
  that slides in from the right when you press the power button) did
  nothing on MangoWM: Mandara asked MangoWM to quit but hung up before
  MangoWM answered, and MangoWM drops a request whose sender has gone. It
  now waits for the answer, so Log out ends your session. If MangoWM can't
  be reached, it asks logind to end the session instead.
- **The power menu tells you when something fails.** Lock, Log out, Sleep,
  Restart and Shut down used to fail silently, for example when the system
  refused or a service wasn't running. Now a notification says what went
  wrong. Lock also uses Mandara's own lock screen directly when logind
  can't be reached, and Lock and Log out now always target your own
  session.

- **Night light says why when it can't warm your screen.** Turning night
  light on used to show "Warm" even when nothing changed, for example when
  another night-light app such as wlsunset or gammastep already controls
  the screen colours, or when the compositor or display driver refuses the
  change. Mandara now shows a notification that names the app when it finds
  one, and `mandara msg nightlight status` lists it too. If night light ever
  loses its connection to the compositor, turning it off and on again
  reconnects it.

### Under the hood

- **Warnings are errors.** Every compiler and linter warning now fails the
  build, across the whole project, and the ones already there are fixed.
- **Version numbers follow what changed.** A new feature anywhere in the
  shell now makes a minor release (like 0.4.0), not only one in its startup
  code. Signed updates came out as 0.3.4 because of this; the next release
  with a new feature gets the minor number.

## 0.3.4 — 2026-10-31

Signed releases: Mandara now checks that an update really comes from its
maker before installing it.

### Improved

- **Signed updates.** Every release is now signed with Mandara's own release
  key, and Studio's Update now, `mandara update` and `mandara install` check
  that signature before installing anything. If someone replaced the files
  of a release on GitHub without the key, Mandara refuses the update and
  tells you why, instead of installing it. To update, open Mandara Studio
  (click the grid button at the start of the bar, or press Super+Space and
  search for "Studio"), go to About and press Update now.

## 0.3.3 — 2026-10-31

The last open finding from the security review, and icons that say what
they do.

### Fixed

- **Your own copy of Mandara never runs as root anymore.** Studio's
  administrator actions (switching the login screen, applying its look,
  unlocking keyrings at login) used to run the `mandara` in your home folder
  as root, which your account, or malware in it, could replace before you
  approved the prompt. They now only run a copy that root owns and nobody
  else can change: a package's `mandara`, or Mandara's new admin helper.
  `mandara install` sets the helper up for you; on an existing install,
  Studio sets it up the first time it needs it, with one extra approval.

### Improved

- **Icons that say what they do.** The wallpaper generator now uses a
  brush, "Surprise me" a die, and What's new a release-notes page, instead
  of generic sparkles. Star counts for plugins and cursor themes are
  written out ("1.2k stars") instead of a star symbol.

## 0.3.2 — 2026-10-31

A security release. Thank you to the person who reviewed Mandara and
reported what they found on GitHub.

### Fixed

- **Plugins stay in their sandbox.** A plugin with the `commands`
  permission could ask Mandara to run any command, including ones that
  start programs or add themselves to your startup apps. Now plugins may
  only use the interface: open panels, control media and volume, post
  notifications, add notes and to-dos. Everything else is refused, and
  Studio describes the permission honestly.
- **A window's title can't change your compositor config.** Picking a
  running window in Studio's window rules copied its title into your
  MangoWM or Hyprland drop-in as-is, so an app could choose a title that
  added its own line. Titles are now cleaned before they're written, for
  every compositor.
- **Plugins can't freeze the shell or eat its memory.** Each plugin gets at
  most 64 MiB, a plugin can no longer sleep past its time limit, and the
  size of what it draws is capped. A plugin that crosses a limit is simply
  switched off.

### Improved

- **Marketplace plugins stay with their publisher.** If a plugin's
  repository is renamed or handed to someone else, Mandara stops updating
  it instead of quietly following, and the first install is now checked
  against the release's checksums too, not just updates.

## 0.3.1 — 2026-10-30

Multi-monitor setups get the right sizes everywhere, the clock keeps up
with time changes, and a handful of fixes from your reports on GitHub.

### Fixed

- **The bar and dock fit each monitor again.** With two monitors, starting
  Mandara right after a compositor reload could give each monitor's bar
  and dock the other one's size, leaving the laptop without a bar and a
  small bar floating in the middle of the big screen. Mandara now matches
  every surface to its monitor by name, so the order the monitors are
  listed in no longer matters.
- **Full-screen overlays cover the screen you're on.** The session menu,
  wallpaper picker, window switcher and password dialogs opened on a
  bigger second monitor used to be laptop-sized and centred. They now open
  on the monitor you're using, at its size.
- **The clock follows time changes right away.** Changing the time zone,
  switching on automatic time, or the clock being corrected from the
  internet now updates the bar, the desktop clock and the lock screen at
  once, instead of after you change the clock format or wait for the next
  minute.
- **Even buttons in Themes → Looks.** "Restore my look" was taller than
  the buttons next to it. They're all the same size now.
- **The new-note button works again.** Pressing + in the Notes panel or
  card created a note and threw it away in the same moment, because
  Mandara tidies up empty notes you leave behind and the brand-new note
  was still empty. Now the note you just opened stays put until you've
  typed something, and an empty one is only cleaned up once you leave it.

### Improved

- **Pomodoro settings are one click away.** The Pomodoro panel and card
  have a settings button that opens their Studio page, where you choose
  how long focus sessions, short breaks and long breaks last, and how many
  sessions come before a long break.
- **Your wallpaper folder follows your language.** New installs keep
  wallpapers in the Wallpapers folder inside your own Pictures folder, for
  example ~/Imagens/Wallpapers on a Portuguese system, instead of always
  ~/Pictures/Wallpapers. If you already have wallpapers in
  ~/Pictures/Wallpapers, Mandara keeps using it.
- **New lengths show right away.** Change the focus or break length while
  the timer hasn't started and it updates on the spot. A session that's
  running or paused keeps its time.

## 0.3.0 — 2026-10-30

A calmer, tidier Studio, and your clock and your location finally agree
with each other.

### New

- **Time zone and internet time in Studio.** Studio → Date, time &
  location now shows your system clock: its time zone, with a search to
  change it, and a switch to set the time automatically from internet time
  servers. Mandara asks for your password before changing either.
- **A heads-up when your clock is in the wrong time zone.** If your
  clock's time zone doesn't match the place you've set, Studio tells you,
  for example "Alexandria is in Africa/Cairo, but your clock uses
  Asia/Riyadh", and fixes it in one click. A wrong time zone puts the bar,
  the lock screen and prayer times off by an hour, and it often only shows
  when daylight saving time starts or ends. Scripts can use `mandara msg
  time` too.

### Improved

- **Studio is much easier to find your way around.** Every page is now a
  short list of collapsible sections, so instead of one long scroll you
  see what a page holds at a glance. A closed section shows a preview of
  its settings and how many you've changed, and its Reset works without
  opening it. The first section opens for you, Studio remembers the ones
  you open, and pages with several sections have Expand all and Collapse
  all next to the title. Search still opens everything.
- **Related settings live together.** The bar's layout, spacing and screen
  frame are now separate sections, and so are its drop-down panels and how
  they animate. Pop-ups are split into where they appear and what they
  show, the launcher's results have their own section, and the Themes,
  Wallpaper and Launcher sections are ordered from everyday to occasional.
- **Long extras tuck away.** Designed themes, MangoWM's tag & layout
  studio, which displays show each part of the shell, and the sound
  previews start folded, so the settings you use most come first.
- **One location really is one location.** Weather and prayer times now
  follow the location in Studio → Date, time & location by default, so
  typing your coordinates there is enough. A plugin only uses a place of
  its own if you give it one, and "Use one location everywhere" still
  overrides even that.
- **Clearer "Locate me" errors.** When your system's location service
  (GeoClue) can't find you, which happens a lot because many Linux systems
  ship it without a lookup service, Mandara now says so and suggests IP
  lookup or typing your city.

## 0.2.0 — 2026-10-30

A lock screen that accepts your password, brightness controls for laptops,
and release notes you can read right inside Mandara.

### New

- **Brightness slider.** The sidebar's quick settings now have a
  brightness slider, right under the toggles. It shows up on laptops, and
  on desktops whose monitors support DDC/CI.
- **Brightness keys just work.** The laptop brightness keys now change the
  screen brightness out of the box, with the on-screen display. If your
  compositor config already binds them, Mandara leaves yours alone.
- **What's new in Studio.** Studio → About has a new What's new card with
  every release's notes. The version you're running starts open, and you
  can open any other release to read what it brought.
- **See what's coming before you update.** When a new version is out, the
  update card in Studio and `mandara update` list what's in it before you
  install it, and `mandara update apply` shows what's new once it's done.
- **`mandara changelog` in your terminal.** It shows this version's notes,
  or `mandara changelog 0.1.1` for one release, `--since 0.1.0` for
  everything an update brought, and `--all` for the whole history.
  `--markdown` and `--json` are there for scripts.

### Fixed

- The lock screen could say your password was wrong when it wasn't. This
  happened when Mandara's own PAM file was installed, for example by the
  Arch packages: it only described how to check passwords, so the extra
  account check fell back to a rule that refuses everyone. The lock screen
  now only checks your password, like other screen lockers do, and the PAM
  file is complete too. You don't need to change anything; updating fixes
  it. Thanks for reporting it on GitHub!

### Under the hood

- Each GitHub release now uses its changelog entry as its release notes,
  and the release pipeline dates the entry when it ships.
- The demo sandbox used for screenshots and tests can no longer reach real
  monitors over DDC/CI.

## 0.1.2 — 2026-10-30

A small release that makes notifications and the notification center get
along.

### Fixed

- Opening the notification center now clears the pop-up cards off the
  screen. The cards that were showing move into the list, and anything
  that arrives while the center is open lands straight in it, already
  marked as read, instead of popping up on top of it. Close the center
  and new notifications pop up as usual again. This works the same for
  the notification panel and the sidebar's Notifications tab. Thanks for
  the report on GitHub!

## 0.1.1 — 2026-10-30

The first round of fixes from your feedback on 0.1.0. Thank you to
everyone who tried it, reported bugs and opened issues.

### Improved

- **Calmer out of the box.** Fewer plugins start switched on (21 of 43),
  so a fresh install feels lighter. Wallhaven browsing and cursor themes
  are now optional plugins. They're off by default, and off really means
  off: no network calls and no cursor changes. If you're upgrading, you
  keep exactly the plugins you had.
- **Theming your other apps is now your choice.** GTK, Qt/Kvantum,
  terminals, editors and compositor borders all start switched off.
  Mandara remembers what it changes, and switching an app off puts its
  original files back. Coming from 0.1.0? Your existing files stay as
  they are. To hand an app back to Mandara, or to clean it up, switch it
  on (or on and off again) in Studio → Themes → Other apps.
- **Tidier Studio.** Scroll bars are slim and hide when you're not using
  them. Looks and Designed themes show as compact swatch lists, with big
  previews one click away, and Other apps is a neat grid of tiles.
- **Liquid MangoWM tags.** Every active tag gets its own pill, and
  neighbouring active tags melt into each other with a smooth liquid
  bridge. Before, viewing tags 1 and 3 together only highlighted tag 1.

### Fixed

- Volume sliders follow your pointer again, even on slower machines.
  They draw where your pointer is while you drag, keep dragging when the
  pointer slips off the thin track, and only send the newest value to the
  audio server, so nothing lags behind. Every slider in the shell gets
  this.
- Rows in Studio light up as soon as your pointer moves onto them, not
  only after you scroll. This was a small GPUI quirk, fixed for every
  hover effect in Studio and the shell's panels.
- The wallpaper picker no longer leaks memory. It used to grow by about
  40 MB every time you opened it. It also can't get stuck invisible while
  holding on to your keyboard, it opens at the right size on every
  display, and an unreadable image now shows a cross instead of loading
  forever.
- The desktop's right-click menu opens at your pointer on displays you
  plug in after Mandara starts, and it can no longer crash the shell by
  asking for a zero-size window.

### Under the hood

- Installing from the Arch recipes in `packaging/aur` works now. Every
  release fills in their real version and checksums.
- The release pipeline's version bump got two fixes, so releases build
  cleanly from start to finish.

## 0.1.0 — 2026-10-29

The first public release of Mandara Shell: a design-first Wayland desktop
shell for MangoWM, Niri and Hyprland, written entirely in Rust on GPUI.

### New

- **One fast native binary.** The bar, dynamic island, dock, launcher,
  sidebar, notification center, wallpaper engine, lock screen, login
  manager and settings studio all run in a single process, rendered on
  the GPU with real spring physics. The whole shell stays under 100 MiB
  of RAM, with about 0.1% CPU when idle.
- **First-class MangoWM, Niri and Hyprland.** Tags or workspaces, live
  window rules, keybinds and layouts. Mandara never overwrites your
  config: it writes its own drop-in file and adds a single include line.
- **Mandara Studio.** Every setting, applied the moment you change it:
  colours, bar styles, spring physics, panels, the compositor, audio,
  displays, login screen and plugins.
- **Colour that follows your wallpaper.** Material 3 palettes extracted
  from your wallpaper, smooth OKLCH colour transitions, and Alexandrian
  signature themes (Mandara Corniche, Montaza Twilight, Mandara Obsidian)
  next to community favourites.
- **Wallpapers with depth.** A desktop clock that tucks behind the
  subject of your photo, AV1 video wallpapers, and a built-in wallpaper
  generator with twelve styles, up to 8K and seamless video loops.
- **Plugins.** 43 built-in plugins, plus sandboxed WebAssembly plugins
  from a community marketplace. Community plugins are checked before they
  install, and ones that fail the check are flagged.
- **Updates by binary patch.** `mandara update` downloads a few
  megabytes instead of the whole release, with the full download as a
  fallback.
- **One-command install.** `mandara install` sets up the binary, the
  packages it needs, your compositor and the login screen, and
  `--dry-run` shows you everything first.
- **Ready for scripts and agents.** Almost everything the UI does is a
  documented `mandara msg` command with JSON replies.
- **Ten languages**, including right-to-left Arabic.
