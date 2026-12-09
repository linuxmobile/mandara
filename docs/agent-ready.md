# Scripting, automation and agents

You can drive Mandara from the command line, in your scripts or through an
AI agent. Almost every action in the bar, panels and Studio is a command on
the running shell. The catalog describes itself (`mandara commands --json`):

```bash
mandara commands --json                      # every command with its arguments and examples
mandara msg --json shell state               # what is open right now, as JSON
mandara msg config get /bar/height           # read any setting; config set /bar/height 30 changes it live
mandara msg --json plugins list              # every plugin, enabled or not, and why one failed
mandara studio plugins --plugin weather --settings   # open Studio exactly where a setting lives
```

For natural language shell commands, see
[Local shell commands](command-agent.md); for conversational chat with a
server you run, see [Local AI](local-ai.md).

You can preview installs and setup with dry runs
(`mandara install --dry-run`, `mandara setup --check`). See the
[command tour](commands.md) and, for contributors and coding agents,
[AGENTS.md](../AGENTS.md).

## What you can build on it

You can script every action the UI can take: bind a command to a key, call
it from a script, or let an AI agent drive your desktop through it. Hooks
run your commands on 27 desktop events (locked, idle, plugged in, battery
low, wallpaper or colors changed, before sleep…), with details in
environment variables.

A long build, a backup or an AI agent can put a progress ring in the bar
with `mandara msg progress set build 40%` and finish with a notification
(`progress done build`). Launcher _skills_ chain commands into one named
step for routines you name. Slash commands (`/g`, `/yt`, `/todo` and your
own) turn the launcher into a command line.

One palette drives the shell and, for each app you switch on, your terminal,
editors, GTK and Qt apps, browsers and compositor borders. Sandboxed plugins
let you extend Mandara safely with bar items, panels and sidebar cards. You
can reach users through the marketplace the day you tag a release.
