# Compositor drivers: contract, coverage and the feature decision (Phase 4)

> **Status:** Phase 4. P4-001 (audit), P4-002 (no API crate), P4-005 (coverage
> inventory, verified by running the suite), P4-006 (how-to) are done.
> **P4-003 and P4-004 are rejected with measurements**, not on preference:
> per-driver features cannot make compositor work measurably faster, because
> 92 % of this crate's compile cost is its `mandara-config` dependency.

## P4-001 — The contract as it is

`crates/mandara-compositor/src/backend.rs` is **94 lines**: the
`CompositorBackend` trait, `write_dropin` (config emission) and
`mandara_binary` (the path keybinds use). Everything the shell needs from a
compositor goes through it. There is no GPUI type in the crate and no
dependency on `mandara-ui`.

### The trait, and what each driver actually overrides

Required: `kind`, `subscribe_events`, `get_navigation_state`,
`get_active_client`, `get_all_clients`, `get_monitors`, `select_primary`,
`toggle_secondary`, `move_client_to`, `toggle_client_tag`, `cycle_layout`,
`dispatch_raw`, `reload_config`.

Provided with a default, overridden only where the compositor differs:

| Method                     | Default                                             | Overridden by                                                            |
| -------------------------- | --------------------------------------------------- | ------------------------------------------------------------------------ |
| `version()`                | `None`                                              | the drivers that gate version-specific config (e.g. Niri 26.04's blur)   |
| `switch_keyboard_layout()` | MangoWM-style `dispatch_raw`                        | Niri, Hyprland, Umbriel (their own requests)                             |
| `apply_cursor()`           | no-op                                               | Hyprland (`setcursor`: it only reads `env` lines for apps started later) |
| `target()`                 | `kind().target()`                                   | never                                                                    |
| `sync_managed_config()`    | emit + write the drop-in, skipping the user's binds | never                                                                    |

The vocabulary is deliberately compositor-shaped rather than a lowest common
denominator: MangoWM and River have bitmask tags (`toggle_secondary` =
`toggleview`, `toggle_client_tag` = `toggletag`), the workspace compositors map
the same calls onto "switch workspace" and "move window". A driver that cannot
express an operation locks the setting in Studio with a reason rather than
pretending.

### The drivers

| Driver          |       LOC | Transport                                                                                        | Version source                       |                            Tests |
| --------------- | --------: | ------------------------------------------------------------------------------------------------ | ------------------------------------ | -------------------------------: |
| `river`         |      1008 | its own Wayland protocols (`river-control`, `river-status`), generated from `protocols/*.xml`    | `None` (no version request)          |                                8 |
| `sway`          |       850 | i3 IPC over `$SWAYSOCK` / `$I3SOCK`                                                              | the running server's `version` reply |                 14 + 4 (`watch`) |
| `umbriel`       |       704 | JSON-lines socket (`$UMBRIEL_SOCKET`)                                                            | its own reply                        |                                9 |
| `mango`         |       686 | one socket per topic under `$MANGO_INSTANCE_SIGNATURE`, polled from one thread                   | `mango -v`                           |                                9 |
| `hyprland`      |       657 | `.socket.sock` (requests) + `.socket2.sock` (events)                                             | `HYPRLAND_INSTANCE_SIGNATURE`        |                  8 + 5 (`watch`) |
| `niri`          |       610 | JSON requests + event stream over `$NIRI_SOCKET`                                                 | its version reply (parsed and gated) |                               13 |
| `kwin`          | 3 modules | Plasma window-management + virtual-desktop Wayland protocols                                     | —                                    |                  1 + 4 (`state`) |
| `aqueous`       | 3 modules | acknowledged JSON state batches (`$AQUEOUS_SOCKET`)                                              | —                                    |                        7 + 4 + 4 |
| `ext_workspace` |    shared | standard `ext-workspace-v1` (serves **labwc and COSMIC**)                                        | —                                    | 5 + 10 (`state`) + 2 (`session`) |
| shared          |  401 + 49 | `stream.rs` (reconnect, line cutting, dedup, live state), `roundtrip.rs` (bounded Wayland waits) | —                                    |                                7 |

### Ownership, threading and reconnection (the part that always surprises)

- **Detection** (`lib.rs::detect`) is a fixed precedence over environment
  variables plus one process/display-owner probe, cached once in a `OnceLock`.
  Its rules are non-obvious on purpose (nested compositors inherit sockets), and
  they are covered by two long table tests — the most valuable tests in the
  crate, because a misdetection is a wrong shell for the whole session.
- **Event streams** are `async_channel::Receiver<CompositorEvent>`; the driver
  owns a socket thread and the shell drains the receiver. Nothing here runs on
  the UI thread.
- **Reconnection** is `stream::Backoff`: exponential with up to 25 % jitter, from
  the driver's minimum up to `MAX_RECONNECT_DELAY` (30 s). A stream that lived
  `STABLE_STREAM` (10 s) resets the backoff; one that flaps keeps growing, so a
  compositor that accepts and drops at once cannot make the shell spin.
- **Waits on Wayland** are all `roundtrip.rs::wait_until`: a `poll(2)` deadline
  around `wl_display.sync`, so a stalled compositor produces
  "The compositor did not respond in time" instead of a frozen shell.
- **Config is not the driver's job.** The trait's `sync_managed_config` delegates
  to `mandara-config`'s emitters (`emit_mango`, `emit_niri`, …), which are tested
  against each compositor's own checker in `mandara-config`. Drivers speak IPC;
  emitters speak config dialect. Keeping that split is what makes the
  non-destructive-dotfiles rule enforceable.

## P4-002 — Is a separate `compositor-api` crate needed?

**No.** The evidence:

- The contract is 94 lines with no UI, no GPUI and no async runtime of its own.
- It has exactly one shared consumer family (`mandara-app`,
  `mandara-services`, `mandara-studio`) and no second implementation of the
  trait outside this crate.
- The traits and models already live in a module (`model.rs`, 172 lines) whose
  types are the ones that would move. Moving them buys a crate boundary nobody
  asked for and forces `mandara-config` and the emitters to be split too.

Phase 4's exit criterion ("the shared API remains independent of UI
implementation details") is already true by dependency: `mandara-compositor`
does not depend on `mandara-ui`, and nothing in its graph does.

## P4-003 / P4-004 — Per-driver features and per-driver crates: rejected

The plan asks for these _where practical_ and says to create a crate only when
it gives meaningful compile isolation. Measured answer:

```
cargo tree -p mandara-compositor -e normal,build  → 146 packages
cargo tree -p mandara-config     -e normal,build  → 135 packages
packages unique to mandara-compositor: 11
```

Those 11 are its own crate plus the Wayland client stack:
`wayland-client`, `wayland-backend`, `wayland-protocols`,
`wayland-protocols-wlr`, `wayland-protocols-plasma`, `wayland-scanner`,
`wayland-sys`, `pkg-config`, `quick-xml`, `downcast-rs`.

**All ten drivers share those 11 packages.** The only per-driver dependency in
the whole crate is `wayland-protocols-plasma` (KWin's window-management and
DPMS) — one package. A feature per driver would therefore save _one package out
of 146_ at best, and cost:

- a `cfg` on every driver constructor, detection branch and test,
- a feature matrix in CI to stop the combinations rotting,
- a build of the shell that can silently lack a compositor.

That is the opposite of the rule "a crate boundary is justified when it gives
independent compile isolation". Because 135 of the 146 packages come from
`mandara-config` (which reaches `mandara-theme` → `mandara-media` → the AV1
decoder, plus toml/kdl/full_moon/xkbcommon), **the lever for faster compositor
work is upstream, not here** — and one part of it is already pulled: the
`encode` feature on `mandara-media` keeps `rav1e` out of this path.

So: no features, no per-driver crates. What a developer gets instead is in
P4-006, and it is what they actually need — a one-crate test loop.

### What _would_ change this verdict

- A driver that needs a heavy dependency of its own (a protocol crate with a C
  library, or a second event loop). None exists today.
- `mandara-config` becoming cheap, which would make the remaining 11 packages
  matter. That is Phase 2/3 work, not Phase 4.

## P4-005 — Coverage: what is tested, verified by running it

`cargo test -p mandara-compositor` → **132 tests, 130 pass, 2 ignored** (2 s).
The ignored pair need a real compositor. What the suite covers:

| Concern                                                                                      | Where                                                                                           |
| -------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| Detection precedence, nesting, inherited sockets, near-miss socket names                     | `lib.rs` (two long table tests)                                                                 |
| Each driver's replies and event parsing: workspaces, windows, monitors, focus, layouts, tags | per-driver `mod tests`                                                                          |
| Malformed and oversized input, unknown entries, partial lines                                | `stream.rs` (line cutting, bursts) + per-driver "skipped not fatal" tests                       |
| Reconnection behaviour                                                                       | `stream.rs::backoff_grows_to_the_cap_and_restarts_after_a_healthy_stream`                       |
| Deduplication of events the shell already has, live state for one-shot queries               | `stream.rs`                                                                                     |
| Timeouts against a stalled compositor                                                        | `umbriel` (`a_command_that_outlasts_the_deadline_is_killed`), `roundtrip.rs` by construction    |
| Version-gated behaviour                                                                      | `niri` (`parses_niri_versions`, 26.04 blur), `hyprland` (`hyprland_057_replies`)                |
| Recorded real-session data                                                                   | `tests/fixtures/{river,sway}` replay                                                            |
| Live sessions                                                                                | env-gated (`MANDARA_TEST_RIVER`) or `#[ignore]` (KWin container, labwc/COSMIC, keyboard layout) |

**The real gap is not unit coverage, it is CI**: only sway and River get their
config checkers run (`compositor-checkers` job). The other eight drivers are
covered by parsers and recorded fixtures only. Adding a headless MangoWM/Niri
job would be the honest next test investment; it is a CI/packaging decision, not
a code one, and it is listed in Phase 8 (P8-002).

## P4-006 — How to work on one driver

```bash
# Everything about one driver, in one crate, without touching the shell.
cargo test  -p mandara-compositor niri            # 13 tests, ~2 s
cargo test  -p mandara-compositor --lib mango     # one module
cargo check -p mandara-compositor                 # the whole contract

# Adding a request or an event: add the parser test first — every driver's
# tests are table tests over recorded input, so a new shape is one row.

# A live session (never against someone's real compositor):
cargo xtask sandbox up                            # headless MangoWM, private buses
cargo xtask sandbox msg <command>
MANDARA_TEST_RIVER=1 cargo test -p mandara-compositor river   # inside a River session

# Config emission for that compositor belongs to mandara-config, not here:
cargo test -p mandara-config emit_niri
```

Rules that apply to this crate specifically (from AGENTS.md):

- Emitters write only to `~/.config/mandara/generated/`; the driver never edits a
  user's file. A driver change cannot touch the non-destructive-dotfiles rule;
  an _emitter_ change must.
- Every option an emitter writes comes from the compositor's own documentation
  and must pass its checker; the tests in `mandara-config` are the proof.
- Test against the sandbox, never a real session. Synthetic input and commands go
  through `cargo xtask sandbox`, which has private buses and a dead system bus.
