# Usage

The few commands you will run most days, the default shortcuts, and where your settings live.

```bash
mandara                 # start (with crash-restart supervisor)
mandara studio          # settings & design studio (opens on Home)
mandara studio displays # straight to a page (docs/studio.md lists them)
mandara studio plugins --plugin weather --settings   # straight to a plugin's settings
mandara setup           # (re)write compositor integration
mandara install --dry-run   # what a (re)install would do: packages, compositor, login screen
mandara --version       # exact build: version, git revision, content hash
mandara msg <command>   # control the running shell
mandara commands        # every command, with arguments and examples
```

Plain `mandara` starts the shell and its restart supervisor, so a crash brings the desktop back instead of leaving you at a bare compositor. Open Studio with `mandara studio` whenever a setting is easier to see than to type. Both read and write the same config file, so there is only one place for your choices to live.

## Commands

Almost everything you can click is also a command. `mandara commands --json` lists them all with arguments and examples, and you can bind any of them to your own keys or call them from a script. A few you will probably use first:

```bash
mandara msg launcher toggle
mandara msg theme set mandara-corniche
mandara msg look apply corniche-dusk
mandara msg desktop edit
mandara msg bar position left
mandara msg wallpaper picker toggle
mandara msg screenshot region
mandara msg notifications dnd on 45m
mandara msg nightlight toggle
mandara msg display profile save Desk
mandara msg idle status
mandara msg network vpn up Office
mandara msg studio displays
```

→ **[The full command tour](commands.md)**, grouped by area.

## Default shortcuts

| Keys                            | Action                                                                  |
| ------------------------------- | ----------------------------------------------------------------------- |
| Super+Space                     | Launcher                                                                |
| Ctrl+Shift+W                    | Wallpaper picker                                                        |
| Super+B                         | Sidebar                                                                 |
| Super+Shift+S · Ctrl+Print      | Screenshot (pick a region)                                              |
| Print                           | Screenshot of the screen                                                |
| Alt+Print                       | Screenshot of the focused window                                        |
| Super+Shift+V or Alt+V          | Clipboard history                                                       |
| Super+Shift+T                   | Light / dark                                                            |
| Super+Shift+E · Ctrl+Alt+Delete | Power menu                                                              |
| Alt+Tab · Alt+Shift+Tab         | Window switcher (new installs; Studio → Window switcher → Bind Alt+Tab) |

Change any of these in Studio → Keyboard shortcuts. If your compositor already uses a chord, Mandara leaves it alone. Its binds go in its own drop-in file, never over yours.

The colour picker has no default key, so it cannot clash with anything. One suggestion is Super+Shift+C running `mandara msg color-picker pick` (MangoWM: `bind=SUPER+SHIFT,c,spawn,mandara msg color-picker pick`).

## Configuration

Your settings live in `~/.config/mandara/config.toml`. Mandara watches that file and applies changes live, and Studio writes to the same file, so editing it by hand and editing in Studio end up in the same place. Generated compositor drop-ins live in `~/.config/mandara/generated/`.

Plugins live in `~/.local/share/mandara/plugins/` once installed. Your own plugins go in `plugins-dev/` next to it, where Mandara hot-reloads them while you work.
