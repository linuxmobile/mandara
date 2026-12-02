# Cargo features and duplicate dependencies (P2-010 … P2-012)

> **Status:** Phase 2 design + audit. The duplication table is measured
> (`cargo tree -d -p mandara-app -e normal,build`, then `cargo tree -i` per
> entry to find the requirer); the feature proposals are not implemented.
>
> Reference: [dependency-graph.md](dependency-graph.md) for cluster sizes,
> [crate-boundaries.md](crate-boundaries.md) for why the bounds are where they are.

## P2-010 — Feature gating today: almost none

The whole workspace declares features in only three crates:

| Crate                            | Features                                                                                                                                      | Purpose                                     |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------- |
| `mandara-app`                    | `alloc-mimalloc`, `alloc-mimalloc-v2`, `alloc-jemalloc`, `alloc-system`, `alloc-system-tuned` (default), `mock-release`, `fake-system-update` | Allocator choice and two test-only switches |
| `mandara-services`               | `mock-release`, `fake-system-update`                                                                                                          | The same two, for sandbox tests             |
| `tools/mandara-delta` (own root) | `archive`, `create`, `verify`, `sign`                                                                                                         | Release tooling vs the shell's apply side   |

**No optional capability is gated.** Inference, OCR, AV1 encoding and every
compositor driver are unconditional, so the four heavy clusters
(candle 136, tract 108, pure-onnx-ocr 144, rav1e 51) are in every build,
including `mandara-webp`-sized work and CI jobs that use none of them.

### Implemented gates

Names are chosen to be visible in `cargo tree -e features` output. All of them
are **on in the distribution build** (default), so nothing user-facing changes.

```toml
# crates/mandara-services/Cargo.toml (shipped as it stands)
[features]
default = ["ai", "vision"]
# Local inference: the command agent's catalog compiler, its two models and the
# tract-backed routing embedder.
ai = [
  "dep:candle-core",
  "dep:candle-nn",
  "dep:candle-transformers",
  "dep:half",
  "dep:tokenizers",
  "dep:llguidance",
  "dep:toktrie_hf_tokenizers",
  "dep:memmap2",
  "dep:tract-onnx",
  "dep:tract-linalg",
]
# Screen text recognition and the wallpaper depth model.
vision = ["dep:pure-onnx-ocr", "dep:tract-onnx"]
```

```toml
# crates/mandara-media/Cargo.toml (implemented in P2-008)
[features]
default = ["encode"]
encode = ["dep:rav1e"] # the AV1 sink; off for decode-only consumers
```

### Measured effect

| Crate              | Configuration                             |      Packages |
| ------------------ | ----------------------------------------- | ------------: |
| `mandara-services` | default (the shipped build)               |           504 |
| `mandara-services` | `--no-default-features`                   | **410** (−94) |
| `mandara-services` | `--no-default-features --features ai`     |           491 |
| `mandara-services` | `--no-default-features --features vision` |           455 |

**Correction to this page's earlier estimate.** It claimed "roughly 250 of its
504 packages" would go. Measured, the win is **94**: the candle/tract/ONNX
closures overlap heavily with what `mandara-services` already compiles (zbus,
image, rustls, serde), so only the packages _no other path_ needs disappear.
The estimate was wrong and the measurement stands; the gate is still worth
keeping because 94 packages (19 %) is a real per-build cost for a developer
working on D-Bus, audio, network or session code.

Optional per-driver features belong to Phase 4 (P4-003), not here; the
compositor crate is 146 packages and all ten drivers share one contract.

### What "off" must do

An optional capability that vanishes must fail **honestly**, in the project's
established way:

1. The `CommandSpec` still exists (so `mandara commands` and the launcher are
   stable) and returns `Err("this build was compiled without local AI")`.
2. Studio shows the control locked with a reason via `registry::locked`, never
   hidden and never silently ignored.
3. No `#[cfg(feature = …)]` may leave a dead branch that returns fake data
   ("Real data only" in AGENTS.md).

That rules out a naive `cfg` sprinkle: each gate needs its failure path written
and tested, which is why this is a separate step from moving code.

### What it cost (measured, now paid)

Gated public modules are reached from **41 call sites outside this crate**:

| Module          | References from `mandara-ui`/`-studio`/`-app`/`-greeter`/`-plugins` |
| --------------- | ------------------------------------------------------------------: |
| `command_agent` |                                                                  13 |
| `local_ai`      |                                                                   9 |
| `models`        |                                                                   9 |
| `ocr`           |                                                                   5 |
| `depth_model`   |                                                                   4 |
| `night_light`   |                                                                   1 |

The external surface is small in _types_ (`command_agent::worker_main`,
`command_agent::catalog`, `command_agent::models`, plus each module's settings
catalog and a handful of command handlers), so the work is:

1. Keep every gated module compiling with the same public names, and give the
   `#[cfg(not(feature = "…"))]` branch a real body: `Err("this build was
   compiled without local AI")` for commands, `None`/`false` for probes, and
   `registry::locked` rows in Studio.
2. Move the optional `use` statements behind the feature in those 41 sites (a
   `cfg` on the call, not on the module: the module keeps its API).
3. Add one CI job: `cargo check -p mandara-services --no-default-features` and
   `--no-default-features --features vision`, so the "off" path cannot rot.
4. Ship with the features on: the distribution build is unchanged, which is what
   the plan's exit criterion ("preserve the normal supported distribution feature
   set") requires.

Effort as delivered: **no caller changed.** Keeping every gated module's public
API (and giving the `cfg(not(feature))` branch a real body) meant the 41 call
sites needed nothing. The work was three stub bodies
(`command_agent::worker_off`, `ocr::recognize`, `depth_model::estimate`), the
`cfg` on the implementation modules, and the feature list. Two lessons:

1. **A gate that keeps its API is cheap; one that removes modules is not.**
2. **Feature sets can differ in more than size.** `--features ai` alone failed
   to compile its benchmark because tract's multithread executor arrives _by
   accident_ through `pure-onnx-ocr`; the `ai` feature now asks for
   `tract-linalg/multithread-mm` itself. This is exactly why the CI job below
   compiles every combination instead of only the shipped one.

### Verification actually run

| Check                                                                               | Result                                                 |
| ----------------------------------------------------------------------------------- | ------------------------------------------------------ |
| `cargo check --locked -p mandara-services --all-targets` (default)                  | clean                                                  |
| `--no-default-features`, `--features ai`, `--features vision`, each `--all-targets` | clean (4 of 4)                                         |
| `cargo test -p mandara-services --lib`                                              | **1404 passed**, 0 failed, 43 ignored                  |
| `cargo test -p mandara-services --lib --no-default-features` (gated paths)          | the stub and the ungated test pass                     |
| `cargo test -p mandara-i18n`                                                        | 25 + 2 + 1 pass with the three new keys in 20 catalogs |
| `cargo check -p mandara-ui` (the 41 call sites)                                     | clean, 3 m 16 s                                        |
| `cargo check -p mandara-app` (the shipped binary)                                   | clean, 1 m 52 s                                        |

The default build is **code-identical** to before: both features are on, so
every `cfg` resolves to the code that already existed. Nothing user-facing
changed, which is why there is no CHANGELOG line.

## P2-011 — Developer feature sets

Proposed sets, each with a purpose, so a subsystem can be worked on without the
whole graph:

| Set         | Command                                                 | What it builds                                                      | Use for                                          |
| ----------- | ------------------------------------------------------- | ------------------------------------------------------------------- | ------------------------------------------------ |
| `minimal`   | `cargo check -p mandara-services --no-default-features` | System integration, audio, network, session — no inference, no ONNX | DBus/network/power work; ~250 fewer packages     |
| `vision`    | `--no-default-features --features vision`               | OCR and depth only                                                  | OCR/depth model work                             |
| `ai`        | `--no-default-features --features ai`                   | Inference only                                                      | Agent/model work                                 |
| `ui-dev`    | `cargo check -p mandara-ui` (deps decide)               | The shell UI with whatever the workspace default is                 | Most UI work                                     |
| `full` (CI) | `cargo check --workspace --all-targets`                 | Everything, as shipped                                              | The gate that keeps optional combinations honest |

**Two jobs stay mandatory in CI**: the full-feature build (already there) and a
new `--no-default-features` check per optional crate, because a gate whose "off"
path is never compiled rots within days. Feature combinations that produce a
misleading product build (e.g. `ai` on but `vision` off while night light needs
both) must be rejected at compile time with `compile_error!` rather than
producing a binary that half-works.

Document which functionality is missing per set in Studio's own locked rows
(that is the user-facing answer) and in this table (the contributor-facing one).

## P2-012 — Duplicate dependencies, and which ones we can actually fix

62 package names appear in more than one version in the shell's build (143
entries). Forcing alignment without evidence is exactly what the plan forbids,
so each of the expensive ones was traced to its requirer:

| Duplicate                                                                                                                                                                     | Versions                | Required by                                                                                                                                         | Ours to fix?                                                                                                                                                                                                                                                                                   |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **`syn`**                                                                                                                                                                     | 1.0.109, 2.0.119, 3.0.9 | 1 ← `full_moon_derive 0.11` (via `full_moon 3.0`, our direct dep in `mandara-config`); 2 ← most derive crates; 3 ← `async-recursion` (via `zbus 5`) | **No.** `full_moon_derive` is at version 0.11 even in `full_moon` 3.1, so the Lua parser keeps `syn 1` until upstream moves. `syn 3` arrives through zbus, i.e. through GPUI. **This is ~65 s of every cold build** (25 + 23 + 16.5 s measured) and it is not addressable from this repository |
| `thiserror`                                                                                                                                                                   | 1.0.69, 2.0.21          | 1 ← `filedescriptor 0.8.3` ← `gpui_linux` (vendored)                                                                                                | **Maybe.** Only path is patching the vendored tree to a `filedescriptor` on thiserror 2, which is a GPUI-platform change (Phase 6 territory, needs the patch matrix)                                                                                                                           |
| `strum`                                                                                                                                                                       | 0.26.3, 0.28.0          | 0.26 ← `rav1d 1.1.0` (our direct dep)                                                                                                               | **No**, until rav1d updates                                                                                                                                                                                                                                                                    |
| `miette`                                                                                                                                                                      | 5.10.0, 7.6.0           | 5 ← `kdl 4.7.1` which is a dependency of `kdl 6.7.1` itself                                                                                         | **No**                                                                                                                                                                                                                                                                                         |
| `fancy-regex`                                                                                                                                                                 | 0.14, 0.17, 0.19        | 0.14 ← `tokenizers 0.21` (ours); others ← `llguidance`/others                                                                                       | **Partly**: `tokenizers` 0.21 vs 0.23 (candle uses 0.23) is our choice, but aligning means moving `mandara-services` to `tokenizers 0.23` and checking the grammar adapter                                                                                                                     |
| `rand`, `rand_core`, `getrandom`, `hashbrown`, `bitflags`, `base64`, `png`, `quick-xml`, `nom`, `roxmltree`, `derive_more`, `downcast-rs`, `rustc-hash`, `parking_lot`, `kdl` | 2–4 each                | Transitive, in several unrelated branches                                                                                                           | **No** without forking; `parking_lot` is deliberate (documented in the workspace manifest)                                                                                                                                                                                                     |
| `tokenizers`                                                                                                                                                                  | 0.21.4, 0.23.2          | 0.21 ← our `toktrie_hf_tokenizers`; 0.23 ← candle                                                                                                   | **Only as a pair**: both must move together, so this belongs with the `ai` gate work                                                                                                                                                                                                           |

### Verdict

- **The single largest avoidable-looking cost is not avoidable.** `syn` ×3 is
  65 s of the 589 s cold run measured in the baseline, and it is upstream of us
  in two directions. Say so instead of pretending a Cargo edit fixes it.
- **Re-evaluate after P1-004 and P2-010**, not before: a gate that removes
  `candle`+`tract`+`onnx` removes `tokenizers 0.23` from the tree entirely, which
  is a bigger win than any version alignment available today.
- **No version alignment is in scope for this phase.** Nothing here is blocked by
  a duplicate; each candidate needs an API and behaviour check that belongs with
  the crate that owns it.

## What the gates are worth, measured

The gates above were added for build-time and dependency reasons; nobody had
measured what they take out of the _shipped binary_. `cargo bloat` on a release
build is impossible here (the profile strips symbols), so this is the dev
profile, where the ranking holds but the absolute sizes differ:

| Build                                                 |       `.text` |
| ----------------------------------------------------- | ------------: |
| default (local AI and text recognition on)            |     147.8 MiB |
| `--no-default-features --features alloc-system-tuned` | **117.9 MiB** |

**29.9 MiB of code, 20 % of it**, is `tract`, `candle` and their friends.
Removing them also removes 24 crates from the graph — they had no other
consumer.

Getting that number required fixing two things that made the gates
**unreachable from the binary**, which is the failure mode a feature nobody
builds is guaranteed to have:

- **Feature unification.** `mandara-app`, `-ui`, `-studio` and `-greeter` each
  depended on `mandara-services` with its default features on, so
  `--no-default-features` on the app changed nothing: cargo took the union.
  All four now say `default-features = false`, and `mandara-app` forwards `ai`
  and `vision` itself, which keeps the default build identical.
- **A stub without `Default`.** `command_agent::worker_off::Job` had no
  `#[derive(Default)]` while the real one did, so the first build with `ai` off
  failed in `mandara-ui` — a missing API the gate's own tests never exercised.

CI now builds the shell itself with the gates off and with each one alone, so
neither can rot again.

### In the shipped profile, and the trap underneath it

A release build with the gates off (`cargo build --release -p mandara-app
--no-default-features --features alloc-system-tuned`, 37 m 15 s) says:

| Shipped binary       |     default |     gates off |                                     |
| -------------------- | ----------: | ------------: | ----------------------------------- |
| File size (stripped) |     191 MiB |   **160 MiB** | −31 MiB                             |
| `.text`              |   142.6 MiB | **117.9 MiB** | −24.8 MiB (−17 %)                   |
| Threads, idle        |          34 |     **27–28** | −6, and the 32-thread budget passes |
| Idle CPU             |      0.33 % |        0.30 % | unchanged                           |
| **Idle RSS**         | **135 MiB** |   **166 MiB** | **+31 MiB — worse**                 |

The last row is reproducible (each binary measured twice, same session
settings) and it is the part nobody would guess: the smaller binary is _more_
resident, because resident code is the code the shell actually touches, not the
code it contains. With the AI stack gone, fat LTO lays the hot paths out
differently and the touched set grows by 30 MiB while `.text` shrinks by 25.
So dropping the AI stack is a **size and thread-count** win, not a memory win,
and "ship without AI to save RAM" is wrong for this profile. Explaining the
layout effect would need a release build with symbols (`strip = false`), which
is a 50-minute rebuild nobody has done.

## Phase 2 exit criteria — how they will be judged

| Criterion                                             | Evidence that will settle it                                                               |
| ----------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| A documented dependency direction exists              | [crate-boundaries.md](crate-boundaries.md) (this phase)                                    |
| AI/OCR/heavy media are isolated or proven unnecessary | `cargo tree -p mandara-services --no-default-features` package count, quoted in the commit |
| New crates have clear ownership and a consumer        | none are proposed without naming the consumer and the caller count                         |
| A focused build avoids optional subsystems            | the `minimal`/`vision`/`ai` sets above, each checked in CI                                 |
| Full-feature builds and tests still pass              | existing CI plus one new `--no-default-features` job                                       |
