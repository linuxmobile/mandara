# Process boundaries (P0-002)

> **Status:** Phase 0 baseline. Crate boundaries and process boundaries are
> deliberately kept apart here: the shell, Studio and the greeter all ship in
> **one binary** today, yet they do **not** all run in one process.
> Phase 3 changes artifacts, not this map.

## The map

```text
                    ┌──────────────────────────────────────────┐
   session start →  │ mandara            (supervisor)          │
                    │  · runs `mandara run` as a child         │
                    │  · probes IPC every 5 s, restarts on     │
                    │    crash or 3 unanswered probes          │
                    └───────────────┬──────────────────────────┘
                                    │ spawn, waits, restarts
                    ┌───────────────▼──────────────────────────┐
                    │ mandara run        (the shell)           │
                    │  · one layer surface set per output      │
                    │  · in-process wasmtime plugin instances  │
                    │  · service actors on a shared executor   │
                    │  · IPC server on $XDG_RUNTIME_DIR/       │
                    │    mandara.sock                          │
                    │  · lock screen (ext-session-lock-v1)     │
                    └───┬──────────────┬──────────────┬────────┘
        spawns detached │              │ spawns       │ spawns on demand
                        │              │              │
        ┌───────────────▼──┐   ┌───────▼────────┐  ┌──▼─────────────────┐
        │ mandara studio    │   │ mandara        │  │ mandara            │
        │ (top-level window)│   │ agent-worker   │  │ panel-capture-     │
        │ single instance   │   │ depth-worker   │  │ worker,            │
        │ own Wayland conn  │   │ renderer-worker│  │ storage-admin      │
        └───────────────┬───┘   └────────────────┘  └────────────────────┘
                        │ config mirror + ping
                        ▼
                  mandara.sock (shell IPC)

   greetd → mandara greeter   (login session process, own Wayland client)
   pkexec → mandara system-update | boot-admin   (root, separate process)
   shell  → mandara-admin  (/usr/local/lib/mandara/mandara-admin, root-owned copy)
```

## Every process, and who starts it

| Process                                  | Started by                                                            | Lifetime                            | Talks over                                                                                                                             |
| ---------------------------------------- | --------------------------------------------------------------------- | ----------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| `mandara` (supervisor)                   | Session autostart (compositor drop-in or user unit)                   | Session                             | Spawns and waits on `mandara run`; probes `mandara.sock`                                                                               |
| `mandara run` (shell)                    | The supervisor                                                        | Until it exits or is restarted      | Wayland, D-Bus (session + system), compositor control sockets, `mandara.sock`, inotify                                                 |
| `mandara studio`                         | Shell (`spawn_studio`, detached with `process_group(0)`), or the user | Until Studio exits                  | Its own Wayland connection, `mandara-studio.sock` (section handoff), `mandara.sock` (config mirror + liveness ping), config file watch |
| `mandara greeter`                        | greetd                                                                | One login session                   | Wayland, D-Bus, PAM                                                                                                                    |
| `mandara lock`                           | User / idle timer                                                     | While locked (in the shell process) | ext-session-lock-v1, PAM                                                                                                               |
| `mandara agent-worker`                   | Shell                                                                 | One inference request batch         | stdin/stdout protocol with the shell                                                                                                   |
| `mandara panel-capture-worker`           | Shell                                                                 | One capture                         | Screencopy buffers                                                                                                                     |
| `mandara depth-worker`                   | Shell                                                                 | One depth inference                 | Files in, file out                                                                                                                     |
| `mandara renderer-worker`                | Its controller                                                        | While the controller lives          | Its own renderer                                                                                                                       |
| `mandara storage-admin`                  | Shell (privileged)                                                    | One action                          | Fixed, revalidated storage actions                                                                                                     |
| `mandara system-update`, `boot-admin`    | pkexec                                                                | One update                          | args, files, package managers                                                                                                          |
| `mandara` as askpass / `sudo -A` wrapper | sudo / an AUR helper                                                  | One prompt                          | argv0-detected in `main`                                                                                                               |
| Plugin instances                         | Shell (wasmtime)                                                      | While loaded                        | **In-process** host calls, not IPC                                                                                                     |

## What is _not_ a process boundary

- **Plugins.** Third-party plugins are WebAssembly components run inside the
  shell by wasmtime, with a per-call time budget and a trap that disables only
  that plugin. They are memory-isolated, not process-isolated. There is no
  separate plugin host process, and no IPC cost per plugin call.
- **Services.** MPRIS, notifications, tray, UPower, NetworkManager, polkit and
  the rest are actors on `mandara-services`' shared executor inside the shell
  process. They never get their own process; they are kept off the UI thread
  by channels, not by a process boundary.
- **The desktop background.** It is painted in software into `wl_shm`
  subsurfaces on the shell's own Wayland connection and a dedicated thread
  (`mandara-wallpaper`), not in a separate process.

## IPC transports

| Transport            | Path / name                                                                                                                                                                                                                                                 | Protocol                                                                                                                                 | Used by                                                          |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| Shell IPC            | `$XDG_RUNTIME_DIR/mandara.sock`, mode 0600                                                                                                                                                                                                                  | One request per connection, newline-terminated JSON `{"args": [...]}` (a bare line of words also works); reply `{"ok", "data"\|"error"}` | `mandara msg`, Studio's config mirror, the supervisor's watchdog |
| Studio handoff       | `$XDG_RUNTIME_DIR/mandara-studio.sock`, 0600, plus `mandara-studio.lock`                                                                                                                                                                                    | One line: the section to show                                                                                                            | A second `mandara studio …`                                      |
| D-Bus session        | —                                                                                                                                                                                                                                                           | MPRIS, notifications, tray, keyring, portals                                                                                             | Service actors                                                   |
| D-Bus system         | —                                                                                                                                                                                                                                                           | UPower, NetworkManager, BlueZ, polkit, AccountsService, logind                                                                           | Service actors, admin helpers                                    |
| Wayland (wl_display) | `$WAYLAND_DISPLAY`                                                                                                                                                                                                                                          | zwlr_layer_shell_v1, wlr-foreign-toplevel, ext-workspace, ext-session-lock-v1, screencopy, wl_touch, …                                   | Shell, Studio, greeter, backdrop's own connection                |
| Compositor control   | MangoWM `$MANGO_INSTANCE_SIGNATURE`; Niri `$NIRI_SOCKET` (JSON + events); Hyprland `$HYPRLAND_INSTANCE_SIGNATURE`/`.socket.sock` + `.socket2.sock`; River `river-control` + `river-status` (Wayland); Sway/KWin/Aqueous/labwc/COSMIC via their own channels | Per-compositor                                                                                                                           | `mandara-compositor`                                             |

### Hard limits that are part of the contract

`crates/mandara-app/src/ipc.rs` fixes what a caller may do: 5 s to send a
request line, 4 MiB maximum request, 32 concurrent clients, 64 queued
requests, 15 s default reply timeout (30 s for display work, 30 min for model
downloads, 65 min for icon/cursor themes, 30 min for boot). The watchdog runs
on its own 5 s probe / 6 s timeout budget and is answered by the **UI thread**,
so an answer proves the UI loop is alive, not just the IPC thread.

Studio's side has its own bounds: 4096-byte section request, 2 s to send it,
5 s waiting for a concurrently starting Studio to listen.

## Supervision, restart and shutdown

- **Crash loop protection.** Crashes are counted inside a 60 s window; more
  than six and supervision gives up. The restart delay starts at 250 ms and
  doubles to a 5 s ceiling. Exit code 75 asks for an immediate restart, and
  more than two of those inside the window are slowed down like crashes.
- **Watchdog.** Three consecutive unanswered probes kill the shell, which then
  restarts like any other crash. A shell that has not answered yet gets 90 s of
  startup grace.
- **Shutdown.** `SIGTERM`, then `SIGKILL` after 8 s (`SHUTDOWN_GRACE`).
- **Studio.** Single instance by lock file plus socket: the holder binds the
  socket; a second invocation hands over its section and exits. Studio asks the
  shell whether it is alive **off the startup path** (`mandara-studio-ping`
  thread); until the shell answers, Studio saves config edits itself, which is
  harmless because the shell ignores a file identical to its own.
- **Helper processes** are short-lived and one-shot; nothing supervises them.

## Facts Phase 3 has to preserve

1. `mandara studio` stays the user-facing command and `org.mandara.studio`
   stays the app id.
2. Studio must keep working when the shell is not running.
3. The shell must keep launching Studio detached (`process_group(0)`, stdio
   null, reaped in a thread) so a Studio crash never takes the shell with it.
4. `mandara run` must remain directly runnable (`mandara run`) and remain the
   supervisor's child; a splash-and-supervise mode without the supervisor is a
   supported path.
5. The root-owned copies (`/usr/local/lib/mandara/mandara-admin`,
   `mandara-greeter`) are picked by `minexec`-style trust checks in
   `mandara-config/src/admin.rs`, not by path guessing. Any target split must
   keep a byte-comparable same-build copy available, or admin actions refuse to
   run (`current_admin_exe` → `None`).
6. Every launcher resolves the executable through `paths::self_exe()` (the
   running image), not `argv[0]`, because the supervisor, Studio and the
   helpers are all re-executions of the same binary.
