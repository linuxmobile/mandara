# Lock screen and Mandara Login

Mandara Login is the login screen. Mandara's native locker covers the lock screen, with Plasma's secure locker taking over on KWin. This page starts with the widgets both screens can show, then covers the login manager and the lock screen themselves. The [full login guide](login-manager.md) has install and configuration detail.

## Widgets on login and lock screens

Open **Studio → Login & Lock Screens → Login → Layout → Widgets** to add a public decoration to Mandara Login. **Add a widget** opens the gallery. A **Copy from desktop** section appears when an eligible desktop widget exists, and it keeps that widget's appearance and position. Expand a placed widget to change its anchor, offsets, scale, or opacity, then use **Apply to login screen** when the draft is ready.

The same editor sits under **Studio → Login & Lock Screens → Lock → Widgets** for Mandara's native locker. On KWin, Plasma's secure locker owns that screen. Studio explains the limitation and leaves the custom lock editor disabled, while login widgets remain available through Mandara Login.

Eligible widgets are clocks, calendars without events, weather, world clocks, countdowns, progress, sky, text and shape decorations, and palette swatches. The copies are independent of the desktop widgets they came from. Notes, messages, account feeds, personal pictures, and widget actions are excluded, because a login screen should not show them. Both collections start empty, and the authentication controls stay above them. Copied countdowns use the next New Year, without their desktop title or private date. World clocks without a city list use the public default cities.

Weather has its own **Public weather location** choice. The editor shows the coordinates before you confirm with **Use this location publicly**. Adding a weather widget does not copy your desktop location. The public configuration permits forecast requests only for visible weather widgets, or for a day-block clock with its weather caption enabled. Studio previews stay offline, including **Preview full screen**. They show the unavailable state until a real screen fetches data. Remove the location to stop those requests.

Widgets reuse their desktop painters, with cached rendering away from the authentication thread. Their clocks refresh when the displayed time changes. An empty collection starts no painter and no weather service.

Public Hijri dates change at local midnight. These screens do not read your private prayer location or sunset adjustments.

<table>
<tr>
<td width="33%" valign="top"><img src="screenshots/greeter.webp" alt="Mandara Login in its Mandara design: a big clock, the avatar and a glass password field floating over glossy cyan, violet and pink ribbons, with the Mandara emblem above the keyboard pill" width="100%"/><br/><sub><b>Mandara Login</b>, the login manager: the <b>Mandara</b> design</sub></td>
<td width="33%" valign="top"><img src="screenshots/greeter-midnight.webp" alt="Mandara Login in its Midnight card design: a quiet clock over one outlined card with the user, password and session, in midnight navy and citrine" width="100%"/><br/><sub>The <b>Midnight card</b> design</sub></td>
<td width="33%" valign="top"><img src="screenshots/greeter-material-you.webp" alt="Mandara Login in its Material You design: a big stacked clock and a tonal card with the scalloped avatar, a filled password field, a round sign-in button and a session chip, in colours from the wallpaper" width="100%"/><br/><sub>The <b>Material You</b> design</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="screenshots/greeter-ghostline.webp" alt="Mandara Login in its Ghostline design: a bracketed wireframe sign-in panel on the left with live readouts and a terminal password line, and a thin stacked clock beside a ruler of the day on the right, on graphite" width="100%"/><br/><sub>The <b>Ghostline</b> design</sub></td>
<td width="33%" valign="top"><img src="screenshots/greeter-chrome-halo.webp" alt="Mandara Login in its Chrome Halo design: a light clock inside a luminous ring of iridescent arcs on the left, and a double-bezel sign-in module with a pill button on the right, on deep ink" width="100%"/><br/><sub>The <b>Chrome Halo</b> design</sub></td>
<td width="33%" valign="top"><picture><source media="(prefers-color-scheme: light)" srcset="screenshots/greeter-meridian-light.webp"/><img src="screenshots/greeter-meridian.webp" alt="Mandara Login in its Meridian design: the name and the typed characters on one hairline across a calm field, over enormous faint numerals" width="100%"/></picture><br/><sub>The <b>Meridian</b> design, light or dark</sub></td>
</tr>
</table>

<table>
<tr>
<td width="50%" valign="top"><img src="screenshots/lock-screen.webp" alt="The lock screen in its Mandara design: the date, a big clock, the avatar and the glass password field over blurred coral, violet and gold ribbons" width="100%"/><br/><sub><b>Lock screen</b>: the <b>Mandara</b> design</sub></td>
<td width="50%" valign="top"><img src="screenshots/lock-screen-material-you.webp" alt="The lock screen in its Material You design: the date, a big stacked clock, and a tonal card with the scalloped avatar, a filled password field and a round button over blurred blue and teal ribbons" width="100%"/><br/><sub>The <b>Material You</b> design</sub></td>
</tr>
</table>

## Mandara Login

Mandara Login is a complete login manager: a [greetd](https://sr.ht/~kennylevinsen/greetd/) greeter in the same binary. Backgrounds are AV1 video clips decoded in pure Rust (no ffmpeg or GStreamer), a slow-zoom slideshow, or a generated OKLCH aurora. The screen has a rolling clock, springy entrances, a breathing avatar ring, typing ripples, a shake on a wrong password, and a cinematic zoom into your session.

### Design it in Studio

Drag every element on a live, smooth preview in Studio → Login & Lock Screens → Login, or start from one of six looks: Mandara, Midnight card, Material You, Ghostline, Chrome Halo, or Meridian.

<p align="center">
  <img src="screenshots/studio-login.webp" alt="Studio: the login screen designer with a live preview, the Try it buttons and the three Looks: Mandara, Midnight card and Material You" width="100%"/>
  <br/>
  <sub>Studio → Login & Lock Screens → Login: the designer with a live preview.</sub>
</p>

### Try it, install it, switch it

`mandara greeter --demo` runs Mandara Login on your session without logging you out, so you can try it safely. `sudo mandara greeter install` prints its plan first, keeps backups, and switches display managers only when you add `--apply`.

→ [docs/login-manager.md](login-manager.md)

The installer asks once whether Mandara Login should be your login screen. It installs greetd and cage, then switches with a backup. `--no-greeter` skips that step, and `sudo mandara greeter restore latest` undoes a switch.

You can switch login screens at any time. Studio → Login & Lock Screens → Login → **Login manager** lists Mandara Login, tuigreet, ReGreet, gtkgreet, nwg-hello, QtGreet, agreety, SDDM, GDM, LightDM, Ly, and LXDM. A greeter that is not installed gets an **Install & use** button, which installs it with what it needs (greetd, cage, LightDM's greeter) through your package manager, then switches. From a terminal, `mandara greeter list` and `sudo mandara greeter use <name> --apply --install` do the same job.

Every switch prints its plan first. It changes only greetd's `command` line or `display-manager.service`, keeps timestamped backups, and never stops your running session. The new login screen takes effect at the next boot.

### Keyrings and KeePassXC

Mandara is gnome-keyring's system prompter. Unlocking a keyring, or choosing a new keyring's password, opens a native Mandara dialog with show and hide, a Caps Lock hint, a strength meter, and an "unlock automatically" choice, instead of a separate GTK window. The password reaches gnome-keyring through gcr's encrypted secret exchange, never in clear text on the bus. If GNOME Shell or another prompter is already running, Mandara waits its turn. Turn the prompter off in Studio → General, and preview it with `mandara msg keyring-prompt demo`.

With Mandara Login, `sudo mandara greeter keyring-unlock --apply` (or Studio → General → Keyrings & passwords) adds the GNOME Keyring and KWallet PAM modules to greetd's login rules. It adds only the ones installed, between clear markers, with a backup. `--remove` undoes it. A password login then opens your keyrings with no prompt at all. This does not apply to autologin, and each keyring's password must match your login password.

KeePassXC databases unlock in Mandara's own dialog, with a database picker, a key file option, and a Caps Lock hint. Open it from quick settings, the launcher, or `mandara msg keepassxc unlock`, and optionally have it asked once at login. Mandara confirms the database really unlocked. The password reaches KeePassXC in clear text on your session bus, where only your own programs can read it. Databases protected by a hardware key open in KeePassXC's own window instead.

## Lock screen

The lock screen uses `ext-session-lock-v1` on every display, with your password checked through PAM. It shows a big clock, your avatar, now playing, weather, a notification count, and battery. Layouts are classic, stacked, or compact. Secondary displays stay black, which is kinder to OLED panels.

Studio → Login & Lock Screens → Lock → **Design** (`lock.design`) offers the same six looks as the login screen: **Mandara**, **Midnight card**, **Material You**, **Ghostline**, **Chrome Halo**, and **Meridian**. Material You brings colours from your wallpaper, a big stacked clock whose weight grows as the screen appears, weather, music, and notifications as tonal chips, and a tonal card with your picture in a scalloped shape. Its password field is filled, with a round button beside it that squares off and shows Material's loading shape while the password is checked.

Anything that runs `loginctl lock-session` locks this screen. Preview it with `mandara lock --demo`. The lock goes up first as plain black, and the look follows once it has loaded. A password check that hangs is given up on after 30 seconds, or at once with Esc. A lock screen that keeps crashing is replaced by a bare one with the default look. If even that fails, the session stays locked and `mandara msg lock` from a TTY starts a new one.

On Plasma Wayland / KWin, lock requests use Plasma's secure locker instead. Mandara waits for its confirmation before reporting a successful lock, and the Mandara lock-screen preview is still available. KWin does not expose the lock-surface protocol Mandara's own locker uses.

### Password symbols

On both screens, each typed character defaults to popping in as one of ten small soft shapes from Material 3's expressive shape set: circle, rounded square, triangle, diamond, pentagon, arch, semicircle, oval, scalloped cookie, and four-leaf clover. The shape holds briefly, then morphs smoothly into a dot. Set this with `lock.password_symbols = "shapes-to-dots"` for the lock screen and greeter `[password].mask = "shapes-to-dots"` for the login screen, with configurable hold times in `lock.password_shape_ms` and `[password].shape_hold_ms`. You can also keep permanent shapes (`"shapes"`) or plain dots (`"dots"`) in Studio → Login & Lock Screens → Login → **Hide typing as** and Lock → **Password symbols**.

A shape depends only on the character's position and a random seed renewed with each attempt, never on the character itself. Neighbours never match. Symbols start at the field's start edge, which is the right edge in right-to-left languages, and keep their places while you type or delete. A full field scrolls by one so the newest character stays visible. Reduced motion skips the pop, the morph, and the fade.

### Lock screen customization

Studio → Login & Lock Screens → Lock tunes the lock screen itself. Clock size is `lock.clock_scale`. Clock tint is `lock.clock_color`: theme text, accent, an OKLCH accent gradient, or muted. The corner vignette is `lock.vignette`. The password field style is `lock.field_style`: glass pill, solid pill, outlined, or underline. Its width is `lock.field_width` and its placeholder is `lock.prompt_text`. The avatar silhouette is `lock.avatar_shape`: circle, squircle, rounded square, or scalloped. A custom greeting goes in `lock.greeting`, which supports `{user}` for your display name.

## Lock screen designs

The four additional designs below use the same presets as Login. Each screen keeps its own selection and background. Designs with a fixed clock layout explain that in the clock settings. Meridian uses a name and password line without an avatar.

<table>
<tr>
<td width="50%"><img src="screenshots/lock-midnight-card.webp" alt="Midnight card lock screen: a quiet clock above an outlined navy card" width="100%"/><br/><sub>Midnight card</sub></td>
<td width="50%"><img src="screenshots/lock-ghostline.webp" alt="Ghostline lock screen: a wireframe card on the left and cyan ruler clock on the right" width="100%"/><br/><sub>Ghostline</sub></td>
</tr>
<tr>
<td width="50%"><img src="screenshots/lock-chrome-halo.webp" alt="Chrome Halo lock screen: a luminous clock ring and a bezel card" width="100%"/><br/><sub>Chrome Halo</sub></td>
<td width="50%"><img src="screenshots/lock-meridian.webp" alt="Meridian lock screen: name and password on one hairline across a warm light background" width="100%"/><br/><sub>Meridian</sub></td>
</tr>
</table>
