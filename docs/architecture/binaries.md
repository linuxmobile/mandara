# Splitting the executable targets (P3-001 … P3-003)

> **Status:** Phase 3 design. No code changed, no binary split attempted.
> P3-001 is verified from the source; P3-002/P3-003 are proposals with their
> costs, and the two numbers they depend on (link time, binary size) are
> **unmeasured on this machine** — they need a release build.
>
> This page is the gate the GPUI Fast prototype waits behind: a smaller Studio
> target makes that spike cheaper and the rollback cleaner.

## P3-001 — How dispatch actually works today

One executable (`mandara`, `crates/mandara-app`, 700 packages) serves five
products. Everything below is current behaviour that a split must preserve.

| Invocation                                                   | What happens                                                                                                                                                                                                                                                                                                                                                            |
| ------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `mandara`                                                    | The supervisor starts `mandara run` as a child, probes IPC every 5 s, restarts on crash (60 s window, 6 crashes, 250 ms → 5 s backoff) and kills after 8 s of `SIGTERM` grace                                                                                                                                                                                           |
| `mandara run`                                                | The shell: layer surfaces, services, IPC server                                                                                                                                                                                                                                                                                                                         |
| `mandara studio …`                                           | `run_studio`: requires `WAYLAND_DISPLAY`; hands its section to an already-running Studio over `$XDG_RUNTIME_DIR/mandara-studio.sock` and exits; otherwise takes `mandara-studio.lock`, binds the socket, starts a config watch, pings `mandara.sock` on a **separate thread** to decide who saves config, starts a `Mirror` to the shell, then runs the Studio GPUI app |
| shell → Studio                                               | `spawn_studio` re-executes `paths::self_exe()` with `studio <section>`, `process_group(0)`, null stdin, reaped in a thread so it never becomes a zombie                                                                                                                                                                                                                 |
| `mandara greeter`                                            | `mandara_greeter::cli::main`; started by greetd                                                                                                                                                                                                                                                                                                                         |
| `mandara install`, `setup`, `update`, `lock`, hidden workers | One-shot CLI paths in `main.rs`                                                                                                                                                                                                                                                                                                                                         |
| root-side helpers                                            | `pkexec mandara system-update` / `boot-admin`, and `mandara-admin` (`/usr/local/lib/mandara/mandara-admin`) — a **root-owned byte-comparable copy** of the running binary, chosen by `mandara_config::admin`'s trust checks, never by path guesswork                                                                                                                    |

What `mandara-app` calls into Studio (the coupling a split must keep):
`studio::run`, `studio::open_at`, `studio::ui_state::{load, flush}`,
`studio::app::{set_users_demo, set_time_demo}`, `studio::agent_settings_catalog`
(passed into `command_agent::worker_main`). Studio calls back into the shell only
through `ShellLink`/`ShellIpc` (implemented in `mandara-app`) — a trait-shaped
seam, not a dependency.

## P3-002 — Independent executable targets

### What a split actually buys, and what it does not

A second **binary target** (`mandara-studio`) in the same package:

- **Does buy:** editing Studio stops relinking the shell executable, and the
  shell binary no longer contains 64k lines of Studio UI (smaller image, less to
  page in at startup).
- **Does not buy:** compile time for Studio. Studio's own graph is 693 packages
  (`mandara-ui` 661 + `mandara-greeter` + `mandara-wallgen` + services), so a
  Studio build compiles almost exactly what the shell does. Anyone promising
  "Studio compiles in a fraction" is wrong; the honest claim is "the _shell_ is
  not relinked for a Studio-only edit".
- **Does not buy:** a smaller `mandara` for people who never open Studio —
  unless Studio is a **separate package** and therefore a separate artifact the
  installer can omit. That is the only version with a packaging consequence.

### The two options

| Option                                                                      | Shape                                                                                              | Pros                                                               | Cons                                                                                                                                                                                      |
| --------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **A. Second bin target** in `crates/mandara-app` (`[[bin]] mandara-studio`) | `mandara studio` execs the sibling binary; falls back to the in-process path if it is absent       | No packaging change; small diff; both binaries always co-installed | Both binaries link the same graph, so disk grows; the shell still contains the Studio code                                                                                                |
| **B. Separate package** (`apps/mandara-studio`)                             | `mandara-studio` becomes its own artifact; `mandara` dispatches to it, erroring clearly if missing | Shell image drops Studio; optional install becomes possible        | Packaging: Nix `package.nix`, Arch/AUR, `install.sh`, `update apply` (two binaries, two signatures), the desktop entry, and `mandara-admin`'s "same contents as the running binary" check |

**Recommendation: A first, and only then B if link time proves to be the pain.**
Option A is reversible in one commit and needs no packaging work. Both keep
`mandara studio` and `app_id = org.mandara.studio` unchanged, which is the
compatibility line the plan draws.

### Invariants a split must keep (each is a test)

1. `mandara studio <section>` still opens Studio on that section, including
   `plugins --plugin ID --settings` and the `--demo` flags.
2. A second `mandara studio` still focuses the first and hands over its section.
3. Studio still works when the shell is not running (it saves config itself and
   lets the shell catch up).
4. Studio is still launched detached (`process_group(0)`, null stdio) so a Studio
   crash cannot take the shell down.
5. `mandara run` without a supervisor still works, and `mandara` still
   supervises its child.
6. Admin actions still find a root-owned copy of the binary that is
   byte-comparable to the build asking for it (`admin::current_admin_exe`);
   a split must not leave the helper copy stale.
7. Version skew between shell and Studio stays a _config_ problem, not a crash:
   both read the same `ConfigStore` and the same `ui_state`.

## P3-003 — Shared contracts

What may move into low-level crates, and what must not:

| Contract                                                               | Today                                                           | Decision                                                                                                                                                                |
| ---------------------------------------------------------------------- | --------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Config schema + `ConfigStore`                                          | `mandara-config`                                                | Already a crate; correct home                                                                                                                                           |
| Theme and palette tokens                                               | `mandara-theme`                                                 | Already a crate                                                                                                                                                         |
| IPC message shape (`{"args": [...]}`, reply `{"ok", "data"\|"error"}`) | `mandara-app/src/ipc.rs`, private                               | **Do not extract.** One protocol, one producer; its bounds and timeouts are unit-tested there. Extracting it into `mandara-ipc` would add a crate for one client family |
| `ShellLink`/`ShellQuery` seam (Studio → shell)                         | `mandara-studio` defines the trait, `mandara-app` implements it | **Keep as is.** This is the pattern that makes a split free: Studio already talks to the shell through a trait, not through `mandara-app`                               |
| Studio UI state (`ui_state`)                                           | `mandara-studio`                                                | Keep: it belongs to Studio                                                                                                                                              |
| `agent_settings_catalog`                                               | `mandara-studio`, passed into services by `mandara-app`         | Keep, but a split must pass it **within** the Studio binary and keep the CLI fallback for `agent-worker` pointed at Studio's crate                                      |

No new crate is proposed by this phase. The config/theme/i18n/media boundaries
from Phase 2 already carry every shared type that matters.

## What actually blocks the split (found while starting it)

The plan said the work is "13 references in `main.rs`". Reading them, only one is
structural and it is bigger than it looks:

`mandara-app`'s AI worker child is started as this same binary and needs
`mandara_studio::agent_settings_catalog` — the typed `config set` tools the model
may call. That function is built from **Studio's settings registry**
(`mandara-studio/src/registry.rs`): labels, help text, controls, bounds, choices.
So the shell cannot drop its Studio dependency without either moving the
registry out of Studio (kilolines, and the registry is Studio's declarative
core) or having the child ask Studio for the catalog out of process.

The other references are the launch path, which becomes "exec the sibling":
`mandara_studio::run`, `open_at`, the three capability globals
(`ShellLink`, `ShellIpc`, `ShellQuery`) and two demo hooks.

That is why the split is a workstream and not an afternoon. Recorded here so
the next attempt starts at the right place: **decouple the settings registry
first**, then the launch path is mechanical.

### The registry cannot move down (attempted, reverted)

The obvious fix — move `mandara-studio/src/registry.rs` (5,059 lines, 16
modules) into `mandara-config` so the shell can read it without Studio — does
not compile, and the reason is structural: **the registry sits above both
`mandara-ui` and `mandara-services`**, with 43 references to them:

- `mandara_ui::plugins::window::{MAX_W_RANGE, MAX_W_PX}`, `AUR_HELPER_AUTO`, and
  `mandara_ui::plugins::wallpaper_depth::ID` — the registry's sliders and
  choices carry _the owning plugin's_ bounds and ids, so the settings table and
  the plugins cannot drift;
- `mandara_services::sysupdate::aur::AurHelper` and
  `mandara_services::updates::installed_aur_helpers` — one control's choices are
  the AUR helpers actually installed.

`mandara-config` is below both, so the move is a dependency cycle. Reverted.

**What the next attempt should do instead**, in this order:

1. **Give the AI worker its own catalog.** The shell's need is one function:
   `worker_main(settings_catalog)`. A static table in `mandara-services` (behind
   `ai`) replaces the function pointer, and a test in Studio asserts the table
   equals `registry::settings()` — the drift guard the registry's own
   bounds-sharing already implies. That removes `mandara_studio` from the
   worker path without moving the registry anywhere.
2. **Then** the launch path: a `mandara-studio` bin target, the shell execs the
   sibling, and the in-process fallback moves behind a `studio-embedded` feature
   that release builds leave off. Only after that does the shell stop linking
   Studio.

Step 1 landed (`a214c3c2`): `crates/mandara-services/data/agent-settings.json`
holds the 1,108 settings as data, built from the registry by a Studio test that
asserts the committed text byte-for-byte, and the shell's worker passes
`mandara_services::command_agent::catalog_file::settings_catalog` instead of
`mandara_studio::agent_settings_catalog`. That removed the _data_ dependency.

### Step 2 is a bootstrap extraction, measured

The shell's remaining 12 references are all the launch path, but they are not
separable as they stand: `crates/mandara-app/src/main.rs` is **one 955-line
file** holding both entry points, and the Studio one needs the shell's own
bootstrap:

| Shared by both entry points                                                                         | Lines |
| --------------------------------------------------------------------------------------------------- | ----: |
| `main.rs` itself (both `run` and `run_studio`, `application()`, `build_registry()`, `build_info()`) |   955 |
| `ipc.rs` (the shell's command socket and `ipc::send`)                                               |   568 |
| `config_mirror.rs` (edits mirrored to the shell, saved locally when it is down)                     |   201 |
| `plugin_relay.rs` (plugin events relayed to the shell)                                              |    38 |

So the workstream is: `mandara-app` becomes a **library** (`mandara_shell`) with
the bootstrap and _without_ Studio, plus two thin binaries — `mandara` (shell,
execs the sibling for Studio) and `mandara-studio` (depends on `mandara_shell` +
`mandara_studio`). Only then does the shell stop linking Studio, and the
measured 41 m 15 s per Studio edit becomes Studio's own link.

That is ~1,800 lines of reshuffle across the entry points, not an afternoon,
and it is the last thing standing between this roadmap and its Phase 3 exit
criterion.

**Step 2 is where a live session is mandatory**: live preview, settings sync,
reconnect, shell-not-running, the single-instance socket and `mandara studio`
launching from the bar all have to be watched, and a headless session cannot see
a single one of them.

### Done (2026-12-02): the split, measured

The library extraction, the sibling binary and the exec dispatch landed, and the
live session confirmed Studio: it runs as `mandara-studio` on Umbriel, 132.9 MiB
resident, live preview and settings sync intact. What the split bought, measured:

|                                    |                                                          before |                                                                                     after |
| ---------------------------------- | --------------------------------------------------------------: | ----------------------------------------------------------------------------------------: |
| Studio symbols in the shell binary |                                                 20,309 (linked) |                                                                                     **0** |
| Shell dev binary                   |                                                         448 MiB |                                                                         **382 MiB** (−66) |
| A Studio-only edit                 | recompiles Studio **and relinks the shell** (41 m 15 s release) | rebuilds `mandara-studio` only — `cargo check -p mandara-app` rebuilds **0** Studio units |
| `mandara studio`                   |                                                      in-process |                                                     execs the sibling; `--demo` forwarded |
| Release tarball                    |                                                   `bin/mandara` |                                                      `bin/mandara` + `bin/mandara-studio` |

The packages that had to learn about it: `xtask` (`SHIPPED_BINARIES`, the dist
build now builds both packages, the tarball carries both), `mandara-app`'s deb
and rpm asset tables, `packaging/arch/PKGBUILD.in`, `mandara install` and
`mandara uninstall`, the Nix package (it builds both and patches both binaries'
rpath), and `mandara update apply`. The release aliases in
`.cargo/config.toml` build `-p mandara-app -p mandara-studio`, so `cargo dist`
and friends produce both or fail.

The shell still carries the bootstrap (`mandara_shell`: config store, IPC client,
config mirror, plugin relay, the GPUI application), which is what Studio links
_up_ to — the dependency points one way now, and that is the whole win.

### Updates carry both binaries

A tarball installs both, and `mandara update apply` moves both:

- The **full archive** path extracts `bin/mandara-studio` beside the shell.
- The **delta** path patches the shell (unchanged) and then applies Studio's own
  patch, produced from the earlier release's Studio binary against the installed
  `mandara-studio`, whose hash `update.json`'s `targets.<t>.studio.binary`
  publishes. Studio's patches are named `mandara-studio-<old>-to-<v>-…` so they
  never collide with the shell's.

If Studio's patch is absent (an older release, or a locally modified binary) the
update goes ahead and only Studio is left behind, with a logged warning: the
shell is already replaced, so failing the whole update would be worse.

## The two numbers, now measured

A clean `cargo dist` on the baseline machine produced them (full table in
[the baseline](../performance/baseline-2026-12-01.md#release-build-measured-2026-12-02)):

| Metric                                                                        | Value                             |
| ----------------------------------------------------------------------------- | --------------------------------- |
| Whole release build                                                           | 48 m 27 s                         |
| `mandara-app`'s own unit — its compile **and the fat-LTO whole-program link** | **30 m 18 s** (63 % of the build) |
| Shipped binary                                                                | **191 MiB**, stripped             |

So the benefit of Option A is no longer a hypothesis: **any change that reaches
the binary costs a ~30-minute relink**, and today that includes every
Studio-only edit, because Studio is linked into the same unit. A sibling
`mandara-studio` target pays its own link and leaves the shell's alone.

What is still missing:

- **The split's own link time** — how long `mandara-studio` takes to link, which
  is only knowable after the target exists. It will be the same order (same
  graph, same LTO), so the win is _not_ "Studio links fast"; it is "the shell is
  not relinked for a Studio edit".
- **A decision on Option B** plus a packaging plan (P3-006) covering Nix,
  Arch/AUR, `install.sh` and `update apply`.
- The 191 MiB is the size argument: Studio (64k lines) and the greeter are inside
  that image.

## Deliberately not proposed

- A Studio process boundary — it **is** one already (see
  [process-boundaries.md](process-boundaries.md)); this phase is about build
  artifacts only.
- Splitting the greeter: it is one greetd session process with its own root-owned
  copy, and nothing links it except the shared UI.
- A `mandara-ipc` crate: one protocol, one producer, already tested.
