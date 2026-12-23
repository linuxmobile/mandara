# App themes

Open **Studio → Templates → Mandara apps** and enable the apps you want to
match Mandara's palette. Every integration starts off. Changing the shell's
theme or light/dark mode regenerates enabled theme files in the background.
Light or dark itself needs none of these switches: with
**Themes → Match the desktop** on (the default), the shell sets the desktop's
color-scheme preference (apps that follow it switch at once), the light or
dark variant of your GTK 3 theme when it is installed, and the dark-theme
switch already present in your GTK `settings.ini` files. When the desktop's
preference changes elsewhere, the shell follows. Apps with an appearance
setting of their own keep it.
The apps themselves are optional and installed separately; Mandara's installer
does not install or launch them.

The chevron beside each switch shows its setup information. Existing GTK,
Qt, Kvantum, KDE, terminal and editor integrations are described in
[Color science](color-science.md). Four more apps have native theme files:

| App       | Generated file, relative to `$XDG_CONFIG_HOME` (normally `~/.config`) | Activate it                                                                                                                                                                                                |
| --------- | --------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Cava      | `cava/themes/mandara`                                                 | Set `theme = 'mandara'` in your config's `[color]` section; press `r` to reload that selection, then `c` for later palette changes.                                                                        |
| tmux      | `tmux/mandara.conf`                                                   | Add `source-file ~/.config/tmux/mandara.conf` to your tmux config, adapting the path if you use another config directory. Reload that file in tmux after a palette change.                                 |
| Zellij    | `zellij/themes/mandara.kdl`                                           | Set `theme "mandara"` in `zellij/config.kdl`. Theme files are reloaded live.                                                                                                                               |
| Spicetify | `spicetify/Themes/Mandara/color.ini` and `user.css`                   | After installing and setting up Spicetify, select `current_theme Mandara` and `color_scheme Mandara` with its `config` command, then run `spicetify apply`. Use `spicetify refresh` after palette changes. |

These built-in switches write only generated files. They do not edit apps' main
configs, run Spicetify or signal other processes. Switching a built-in integration
off removes its unchanged generated files and restores a file it backed up.
If you edited a generated file, your changes are preserved instead. Remove
your own include or theme selection when you stop using an integration.
Firefox's export stays under Mandara's cache and leaves `~/.cache/wal` alone.

Compositor borders use **Studio → Compositor → Integration → Sync border
colors**, where the backend supports it. They use Mandara's validated generated
drop-in, keeping your own compositor settings intact.

### What switching an app on and off does

Every app starts off. Until you switch one on in Studio → Templates → Mandara
apps (or with `mandara msg config set /integrations/gtk4 true`), Mandara writes
nothing outside `~/.config/mandara` and `~/.cache/mandara`. Compositor border
colours are off by default too, in Studio → Compositor.

Switching an app off takes back exactly what Mandara changed. That includes
the import line in `gtk.css`, the `fuzzel.ini` block, the Kvantum link and
selection, and the theme files Mandara created. Any file Mandara had replaced
comes back from its `.mandara-backup`. Mandara records what it applied in
`~/.config/mandara/generated/app-themes.toml`.

**Upgrading from 0.1:** if you never changed the app list, it is now recorded
as off, and the files 0.1 wrote stay exactly as they are. To keep your apps
following Mandara, switch them back on. Switching one on and then off again
also removes what 0.1 added. A list you had changed on purpose is kept as you
left it.

Some apps need one line from you before Mandara's palette takes effect:

- kitty: `include themes/mandara.conf`
- foot: `include=~/.cache/mandara/themes/foot.ini`
- Alacritty: `general.import = ["~/.cache/mandara/themes/alacritty.toml"]`
- WezTerm: `color_scheme = "Mandara"`
- Helix: `theme = "mandara"`
- Neovim: `:colorscheme mandara`
- KDE: Colors → Mandara

Firefox and Zen have their own opt-in export. Mandara writes a pywal-format
`colors.json` to `~/.cache/mandara/themes/firefox/colors.json`. Point Pywalfox
at it, or symlink it to `~/.cache/wal/colors.json` if you do not use pywal.
A `userChrome.css` in the same folder can be `@import`ed from your profile's
`chrome/userChrome.css`.

## GTK apps, including Celluloid and Rufin

The **GTK** switch covers Celluloid and Rufin. In Rufin, choose **System** for
both its theme and accent; an explicit Rufin theme or accent remains its own
choice. Mandara keeps its generated stylesheet beside `gtk.css` in each GTK
config folder. For Flatpak installs of these two apps, it also updates their
existing `~/.var/app/<app-id>/config/gtk-4.0` folders. Open a newly installed
app once before applying colours. No sandbox permissions need changing and
the stylesheet does not depend on Mandara's cache. Existing personal CSS,
imports and symlinks are preserved; switching GTK integration off restores
owned changes. Imported GTK 4 extensions use these same destinations.
Restart an app if it does not reload GTK styles itself.

## Helium and other Chromium browsers

Search **Helium** in **Studio → Templates** and review the **Chromium based**
package. The shared template also covers Chrome, Chromium and Brave. It sets
`BrowserThemeColor`; the browser derives its own theme from that colour, and
web pages keep their own styling.

Read the package's Instructions before enabling it. Its native Linux policy is
machine-wide and affects all profiles sharing the browser's policy directory.
First-time setup requires reviewed administrator approval through polkit;
prepared policy files receive later palette updates without elevation. Helium
uses the shared `/etc/chromium/policies/managed` location. Reload policies or
restart the browser if it does not pick up a change. Mandara neither installs
a browser nor changes an app's theme merely because it appears in the catalog.

## More apps and your own templates

**Studio → Templates** opens on the catalog so you can search available
templates directly. The community and official template catalogs ship inside
Mandara, compressed: opening the catalog, reviewing a template and installing
it make no network request and work offline. Updating Mandara brings whatever
snapshot of both catalogs its build carries. **Review** opens a centered popup
that unpacks just that app and lists the files and commands it uses. Read the
list, then use the card's switch to apply your palette. **Update template**
installs the revision this version of Mandara carries; when it differs from the
one you approved, the review asks again.
Approved revisions keep working offline. Changing a theme, a Look or light/dark mode uses installed files and works
offline. Templates use Mandara's palette, so they work with built-in themes,
wallpaper colours and your own themes without a separate theme for each app.

The catalog is searched as a whole and shown without pagination. Clickable
category chips narrow it to one kind of app; search and category combine.
Each card keeps the template's name, source, category and Update action
together. Its switch enables or retires the template immediately; **Review**
is there when you want to inspect the files first. Catalog entries already
present in **Your templates** are hidden here. The page tabs (the same
underlined bar as Themes, Desktop and Login & Lock) move between **Mandara
apps**, the catalog, **Your templates** and **Template sources**, so one view
never hides below the cards. Apps and their helper programs remain separate
installations. The installer offers Bash for imported scripts; app-specific
helpers are listed in each package’s instructions. **Template sources** lists
each catalog as a card with its own switch and inputs: the two built-in ones
say they ship with Mandara and are read from its snapshot
(`index_url = "builtin:community"` or `"builtin:official"`), and any HTTPS
catalog you add is fetched when the catalog opens. Switch a source off to hide
it without deleting it. In
the config file itself the built-in catalogs keep the form older versions
wrote (their old upstream addresses), so a config saved by this version still
loads in an older one with your catalogs, enabled templates and approvals;
Mandara reads exactly that form as the built-in catalog and never fetches it.
A config from an older version that still has those defaults therefore reads
the built-in catalogs, keeping the templates you enabled, which go on working
as installed. A catalog you pinned to another commit or gave any address of
its own keeps downloading from there. Nothing is approved for you: updating
one from the built-in catalog asks for a fresh review, because its files now
come from the snapshot. Nothing in a catalog is downloaded or enabled merely
by starting the shell.

The snapshot, with the commit it was taken from and the licence notices, is in
[`crates/mandara-services/data/app-templates`](../crates/mandara-services/data/app-templates/SOURCES.toml):
the official templates are MIT licensed (the licence ships beside them), and
the community templates come unchanged from their public repository (minus
screenshots and preview images no template uses). `cargo xtask templates sync`
refreshes it. It leaves out a template that can't be bundled (a file too large,
too many files, a manifest Mandara refuses) with a warning, along with its
entry in the official list, and keeps the committed snapshot when the catalog
can't be built. A preview image too large to bundle that no template uses is
simply left out. The snapshot is read back with Mandara's own template reader
and decompressor before it is kept (`--check` reads the committed one the same
way), so every template the catalog lists installs.

**Run template setup commands** controls the selected templates' setup and
reload commands. Read each app's instructions before enabling its template.
Switch commands off to render files without running imported setup steps. They
run in the background with a deadline and bounded output; failures appear on
this page and in `theme apps status`. Managed file writes preserve symlinks,
back up existing files and undo only changes still owned by the template.
External setup commands follow the imported package's own undo instructions.
If commands are switched off before a template is disabled, its cleanup stays
pending and is retried when you allow commands again. Built-in integrations and
custom templates share an ownership record, so a whole-file template cannot
replace a file that contains managed imports.

Imported KDE schemes merge their colour keys into `kdeglobals`, preserving
unrelated settings. The browser integration can install an owned native-messaging
host on Linux, deliver the palette to the browser extension, and manage its
optional CSS across profiles. Font-size edits preserve unrelated CSS; excessive nesting is reported before a write. An existing host from another installation is
preserved. If that host requires the shared `~/.cache/wal/colors.json` palette,
it appears in the review with a warning: other Pywal apps will read those
colours too. The shared file is never replaced without that approval. In a
user-authored browser template, choose this output explicitly if you want to
share it with an existing host.
When you turn the template off, Mandara restores its files and
notifies connected extensions that its palette is unavailable. Use the browser
extension’s **Disable theme** control to reset its active browser colours;
its native messaging protocol does not provide a remote reset command.
Browser extensions and apps are never installed automatically.

Compositor templates use native validation and reversible changes. MangoWM,
Niri, Hyprland, Umbriel, Sway and Scroll read generated colour includes. Jay and
DriftWM receive edits to their colour keys; labwc uses `themerc-override`.
Mandara backs up existing files, preserves unrelated settings and symlinks, and
restores only the values it still owns when you disable the template. Imported
scripts never replace a compositor's primary config. DriftWM's older catalog
keys are mapped to its current decoration settings. Jay follows its existing
reload policy; if automatic reloading is off, reload its TOML config to see the
new colours.
If you edit or retarget the config file while its native check runs, Mandara
keeps your edit and asks you to apply the theme again.

### Author a template

**Your templates** reads folders of template documents. Add a local folder,
or a git repository and the subfolder inside it. Each folder has a switch, and
every template found in it has its own switch. A repository is cloned once and
fast-forwarded when it updates. Relative `input_path`s resolve beside the
document that declares them.

You can also import a local document:

```bash
mandara msg theme apps import ~/Themes/apps.toml
```

Importing adds entries without enabling new ones. Reusing an existing template
ID or custom-colour name is rejected so an import cannot replace your settings.
A template document looks like this:

```toml
[templates.example]
enabled = true
output_path = '~/.config/example/colors.css'
content = '''
:root {
    --background: {{ colors.surface.default.hex }};
    --accent: {{ colors.primary.default.hex }};
}
'''
```

Use `input_path` instead of `content` for a template file; relative paths resolve
beside the imported document. `output_path` also accepts an array. Paths support
`~`, `$HOME` and the XDG directories. `input_path_modes` can select separate
`dark` and `light` files, and `requires_path` skips clients not installed yet.

The renderer exposes `colors.<role>.default`, `.dark` and `.light`, Material
colour roles, Mandara's semantic and terminal colours, tonal `palettes`, `mode`,
`image`, `config_dir`, `config_file` and `config.shell.font_family`. Formats
include `hex`, `hex_stripped`, `rgb`, `rgb_csv`, `rgba`, `hsl` and `hsla`.
Filters support channel changes, alpha, hue rotation, contrast and colour
blending. Conditions and loops use `<* ... *>` blocks.
Loops expose `loop.index` starting at zero, plus `loop.first` and `loop.last`.

Documents can declare `[config.custom_colors]`, including different light/dark
sources and optional harmonisation. Advanced entries support `index` ordering,
`compare_to` and `colors_to_compare`, GTK extensions, dynamic input/output paths,
and `pre_hook`, `post_hook` and `undo_hook`. Post hooks run with bounded
concurrency; `hook_async = false` waits for earlier hooks before running.
Commands require the setup-command
switch. Input and output sizes, render work and command runtimes are bounded;
invalid templates report an error without silently falling back to another
colour or replacing unrelated configuration.

Useful commands:

```bash
mandara msg theme apps catalog          # the catalogs; add refresh to fetch added sources again
mandara msg theme apps enable community:rofi  # install and review; does not activate
# Set APPROVAL_TOKEN to the token returned by the review after reading its file and command list.
mandara msg theme apps enable community:rofi "$APPROVAL_TOKEN"
mandara msg theme apps disable community:rofi
mandara msg theme apps status
mandara msg theme export                # files, skipped entries and errors as JSON
```

Format references: [Cava](https://github.com/karlstav/cava#configuration),
[tmux](https://man.openbsd.org/tmux#STYLES),
[Zellij](https://zellij.dev/documentation/themes.html), and
[Spicetify](https://github.com/spicetify/cli/blob/main/Themes/SpicetifyDefault/color.ini).

The review names the selected package. Focus its file list with Tab, then use
the arrow keys, Page Up/Down or Home/End. Escape closes the review.

Native compositor theme edits keep the 20 newest timestamped recovery copies
per file. The original backup used by managed-file undo is kept separately.

Owned files and import lines record their recovery information before they change. Interrupted apply or undo resumes at the next sync. Read or save failures keep that information for another try; recovered files, backups and removals are synchronized before the record is cleared. Failed record deletions also retry their directory sync. Restored originals keep their file identity, including symlinks.

Conflicts preserve personal edits, and import updates refuse to claim an existing personal line. When a managed file's original backup is missing, Mandara takes back its own generated file, keeps a file you changed since, and stops managing that path instead of warning on every sync. If a compositor check and its rollback both fail, the error keeps the original diagnostic and points to the pre-edit backup when one exists.

Browser CSS requests recheck the active integration after waiting for the theme worker, so a queued request cannot re-enable styling after it has been switched off. Catalog and review controls follow the interface’s reading direction.

The approval review also lists native actions, including applying a KDE color scheme and notifying running apps. These actions are separate from optional setup commands. All catalog entry controls, paging and review actions can be reached with the keyboard.
