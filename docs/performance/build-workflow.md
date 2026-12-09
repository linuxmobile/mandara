# Build workflow: profiles, aliases and the measured loop (Phase 1)

> **Status:** Phase 1 (P1-001 … P1-005). Every number here was measured on the
> machine described in [baseline-2026-12-01.md](baseline-2026-12-01.md); the raw
> evidence is the `--timings` reports in `target/cargo-timings/`.

## P1-001 — The profiles as they actually are

Verified against `Cargo.toml`, `.cargo/config.toml` and `.github/workflows/ci.yml`.

| Profile          | Settings                                                                                                                                                                                          | Purpose                                                            | Trade-off                                                                                                            |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| `dev` (default)  | our code `opt-level 1`, `debug = "line-tables-only"`, `split-debuginfo = unpacked`; deps `opt-level 2`, no debug; `wgpu-types` debug assertions off; `rav1d` and `mandara-media` at `opt-level 3` | Interactive development: run the shell in the sandbox and watch it | Our own code is the most expensive thing to compile here (see P1-002)                                                |
| `test`           | `opt-level 0`, `debug = false`, `incremental = false`; deps `opt-level 1`                                                                                                                         | CI and `cargo test`                                                | A separate artifact set from `dev`, deliberately: assertions and small artifacts                                     |
| `release`        | `opt-level 3`, `lto = "fat"`, `codegen-units = 1`, no debug, stripped, `panic = "unwind"`                                                                                                         | The shipped binary                                                 | Minutes of linking; never for iteration. `panic = "unwind"` is required by the plugin guard and the PAM conversation |
| `release-native` | `release` plus `-C target-cpu=native`                                                                                                                                                             | Fast local benchmarking                                            | Not portable                                                                                                         |
| `profiling`      | `release` with thin LTO, 16 CGUs, symbols kept                                                                                                                                                    | `perf`, `samply`, `heaptrack`                                      | Not for shipping                                                                                                     |
| `fast`           | `release` with thin LTO, 8 CGUs                                                                                                                                                                   | A _runnable_ optimized binary without fat-LTO cost                 | Not a distribution build; still links the whole graph                                                                |

Aliases in `.cargo/config.toml`: `cargo dist` (= `build --release -p mandara-app`),
`cargo fast` (= `build --profile fast -p mandara-app`), `cargo native`,
`cargo profiling`, `cargo xtask`, and — added by this phase — `cargo quick`
(= `check --workspace --all-targets`).

What CI actually runs (the contract a profile change must keep working):
`cargo build --workspace --profile test --locked`, `cargo test --workspace
--locked`, `cargo clippy --workspace --locked --all-targets`,
`cargo check --locked -p mandara-app --no-default-features --features <alloc>`
for each allocator, and `cargo xtask status`.

## P1-002 — Candidate fast profiles, measured

The question was whether a dedicated iteration profile is worth a third artifact
set. Five full builds of one slice were compiled from scratch, each in its own
profile directory: `cargo build -p mandara-compositor` (146 packages, protocol
and config code, no GPUI). Wall clock and the per-unit times come from
`--timings`.

| Run | Profile                                  |      Wall | Unit time | `mandara-config` |
| --- | ---------------------------------------- | --------: | --------: | ---------------: |
| A   | `dev` as shipped (ours@1, debug, deps@2) | **160 s** |     723 s |        **101 s** |
| B   | ours@1, debug, **deps@0**                |     138 s |     507 s |             99 s |
| C   | ours@0, no debug, deps@0                 |  **67 s** |     414 s |             29 s |
| D   | ours@0, no debug, **deps@2**             |     121 s |    1024 s |             29 s |
| E   | ours@1, **no debug**, deps@2             |     185 s |    1138 s |             91 s |

Comparing per-unit times (valid across runs even though whole-run totals differ,
because each run rebuilt proc macros fresh or not):

- **`opt-level 1` on our own code is the cost, not debug info.** `mandara-config`
  costs 101 s at opt-level 1 with line tables (A) and 91 s at opt-level 1 without
  them (E), but 29 s at opt-level 0 (C, D). Debug info is ~10 %; the
  optimization level is ~70 %.
- **Dependency optimization is the other half** (A 160 s → B 138 s), and it is the
  half that `dev` deliberately pays for: the profile comment is explicit that
  GPUI renders badly unoptimized.

### Decision (and when to revisit it)

**`dev` stays as it is. No new profile is added.**

- The 24 % a `D`-style profile buys (160 s → 121 s) comes with our own UI code at
  opt-level 0, which is exactly what `dev`'s `opt-level 1` exists to prevent, and
  C's 2.4× (67 s) also strips the optimization that keeps GPUI smooth.
- We cannot measure the runtime cost of that trade yet: **P0-008 (runtime
  baseline) is still open.** Per the project rules, a change that could regress
  frame times must not be made before there is something to compare against.
- The everyday loop does not need a build at all. `cargo check` skips codegen:
  the same slice is **70 s cold** and `mandara-config` alone is **13 s** instead
  of 101 s. That is a 7× difference in the crate people most often wait for.

**Closed (2026-12-02).** The decision stands, and the condition it was waiting
for never arrived in the form expected: P0-008 measured idle CPU and memory, not
frame times, so nothing exists that could show whether `opt-level 0` hurts our
UI code — the one thing `dev` pays for. `dev` therefore keeps our code at
`opt-level 1`, and the iterate profile stays a rejected candidate until someone
runs W5 (scrolling and animation) with and without it. What is _not_ deferred is
the cheaper lever: `cargo check` is the everyday loop (7× cheaper than the same
slice built), and it needs no profile at all.

## P0-004/P0-005 — What the build actually costs, by change type

Measured on the baseline machine (Ryzen 7 5700U, 16 threads), each number from
`cargo --timings` or the wall clock of one run:

| Change                                         | Command                                  |                                                               Cost |
| ---------------------------------------------- | ---------------------------------------- | -----------------------------------------------------------------: |
| Type error anywhere                            | `cargo check -p <crate>`                 |                13 s (`mandara-config`) to 1 m 52 s (`mandara-app`) |
| One crate's code, dev                          | `cargo build -p <crate>`                 |                                                  seconds to ~1 min |
| Whole workspace, dev                           | `cargo build -p mandara-app`, cold cache |                                          **13 m 42 s** (523 units) |
| Crates after `mandara-services` feature change | `cargo build -p mandara-app`             |                  4 m 21 s (rebuild of dependents, no release link) |
| **Anything that reaches the binary, release**  | `cargo build --release -p mandara-app`   |         **+30 m 18 s** of fat-LTO link (the unit is `mandara-app`) |
| Studio-only edit, release                      | same                                     | **41 m 15 s** measured — Studio recompiles _and_ the shell relinks |
| Whole release build, empty `target/release`    | `cargo dist`                             |                      **48 m 27 s** (961 units, 11,417 s unit time) |
| Tests                                          | `cargo test --workspace`                 |     not measured (deferred: the only remaining unmeasured profile) |

Two conclusions worth acting on:

- **The link is the wall.** 30 of the 48 minutes of a release build is one unit,
  and every edit under it pays that again. That is what the Studio split would
  remove for Studio edits (41 m 15 s → Studio's own link).
- **`cargo check` is the only cheap loop** for our crates, and it is 7× cheaper
  than building the same slice — the reason `cargo quick` exists.

## What the fat-LTO link costs (measured 2026-12-02)

The shipped `release` profile is `opt-level = 3`, `lto = "fat"`,
`codegen-units = 1`. `[profile.linkfast]` is the same thing with
`lto = "thin"` and four codegen units. Both built from an empty target directory,
same 961 units:

|                                     |            `release` |             `linkfast` |           |
| ----------------------------------- | -------------------: | ---------------------: | --------- |
| Whole build                         |            48 m 27 s |          **20 m 51 s** | **−57 %** |
| `mandara-app` unit (compile + link) |            30 m 18 s |           **7 m 50 s** | −22 min   |
| `.text`                             |            142.6 MiB |              153.9 MiB | +11.3     |
| Binary (stripped)                   |              191 MiB |                208 MiB | +17       |
| CLI startup (`mandara commands`)    |                11 ms |                   8 ms | noise     |
| Idle RSS (Umbriel, 720p)            |              135 MiB |              157.8 MiB | **+22**   |
| Anonymous, threads, idle CPU        | 20 MiB / 34 / 0.33 % | 21.7 MiB / 28 / 0.33 % | ~same     |

So the whole-program link is 22 of the 48 minutes, and buying it back costs
**22 MiB of resident memory** and 17 MiB of disk — the same layout effect the AI
gates showed from the other direction: looser code is larger _and_ more resident,
because resident code is what runs, not what exists.

The conclusion is not "switch the release profile" — frame times are not measured,
and the project rule is that speed wins over memory until they are. It is:

- **Keep `release` as shipped.** Nothing here justifies changing what users run.
- **Use `linkfast` when you need a release-like binary in a hurry** — `cargo build
  --profile linkfast -p mandara-app` lands in `target/linkfast`, so it never
  disturbs `target/release`. Half an hour for every full-binary verification is
  the difference between measuring a change and skipping it.
- **`cargo check` is still cheaper than either** for the everyday loop.

## P1-003 — The command for each workflow

| You want to…                          | Run                                                                      | Why this one                                                                                      |
| ------------------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------- |
| Catch type errors after an edit       | `cargo check -p <crate>`                                                 | No codegen; the fastest possible signal (sec–min)                                                 |
| Type-check everything, tests included | `cargo quick`                                                            | Same as `cargo check --workspace --all-targets`; what review needs                                |
| Run one crate's tests                 | `cargo test -p <crate>`                                                  | Keeps to one artifact set (`test` profile)                                                        |
| Run the whole suite                   | `cargo test --workspace`                                                 | CI parity; slow first time                                                                        |
| Lint                                  | `cargo clippy -p <crate> --all-targets` (or `--workspace` before a PR)   | Warnings are errors in this workspace                                                             |
| See a change in the shell             | `cargo build -p mandara-app` then the sandbox (`cargo xtask sandbox up`) | `dev` profile: optimized dependencies, so the UI is honest                                        |
| A faster runnable optimized binary    | `cargo fast`                                                             | Thin LTO, 8 CGUs; not for distribution                                                            |
| Performance work                      | `cargo profiling` + `mandara msg diagnostics frames`                     | Symbols and line tables for `perf`/`samply`                                                       |
| Time one hot function in isolation    | `cargo bench -p mandara-core`                                            | Release-mode micro-benchmarks of springs, liquid outlines and color conversion; no display needed |
| The shipped binary                    | `cargo dist`                                                             | Fat LTO, one CGU; the only build whose numbers count                                              |
| Probe one crate's compile cost        | `cargo check -p <crate> --timings` then `cargo xtask timings`            | The second prints the ranking this page is built from                                             |
| New or changed translations           | `MANDARA_I18N_DUMP=1 cargo test -p mandara-i18n`                         | Refreshes `locales/keys.txt`                                                                      |
| Changed a magic-number literal        | `MANDARA_LITERALS_DUMP=1 cargo test -p mandara-ui --test no_hardcoded`   | Rewrites the ratchet counts                                                                       |

Rules of thumb that follow from the numbers, worth stating plainly:

- **Never run `cargo dist` to look at a change.** It is the slowest thing in the
  repository and nothing about it is incremental.
- **A check is not a build.** They use different artifact sets; switching between
  them costs a full codegen the first time.
- **Focused beats global.** `cargo check -p mandara-webp` is 0.4 s and
  `cargo check -p mandara-app` is 700 packages. Reach for the smallest crate that
  can show the error.

## P1-004 — Compiler caching (`sccache`)

**Not adopted now.** Evaluated, but the conditions the plan sets are not met:

- `sccache` helps when the _same_ compilation repeats across checkouts, branches
  or a reset `target/`. It does nothing for a first compile of a new profile or
  a changed flag set, which is where this project's time goes (proc macros and
  duplicate `syn` majors, see
  [dependency-graph.md](../architecture/dependency-graph.md)).
- Every cache key includes the flag set, so the two artifact sets (`dev` and
  `test`) and the sandbox's separate binaries multiply entries rather than
  sharing them.
- It adds a required tool to CI and to the Nix runners, and the plan says to
  keep it optional if it complicates either. The Nix build is sandboxed and
  hermetic; a cache there would need care to keep reproducible.

To try it locally without changing the repository:

```bash
cargo install sccache
RUSTC_WRAPPER=sccache cargo check -p mandara-app
sccache --show-stats          # hit rate, and where the cache lives
```

Revisit after P2-012 (duplicate majors): removing two of the three `syn` builds
makes every cold compile cheaper for everyone, cached or not.

## P1-005 — Build-time regression tracking

### The tool: `cargo xtask timings`

```bash
cargo check -p mandara-compositor --timings
cargo xtask timings                    # newest report, top 15
cargo xtask timings --top 30 --json     # for a script or a diff
cargo xtask timings --report target/cargo-timings/cargo-timing-….html
```

It reads Cargo's report and prints the accumulated unit time, the measured span,
the slowest units and **per-crate totals summed across versions** — which is the
number that matters, because the same crate is often built more than once. On
the run recorded in this page it printed `syn` at **102 s across 5 builds**,
ahead of `mandara-config` at 91 s; counting three "syn builds" by hand had
under-reported it.

### The policy (proposed, still not enforced in CI)

Thresholds in CI on shared runners are noise, and the plan says not to add them
until runners are stable. The proposal:

1. **Keep the raw reports.** `cargo <…> --timings` writes HTML to
   `target/cargo-timings/`. Copy the interesting one next to its baseline page
   (`docs/performance/`) only when a report is quoted in prose, so a number in
   the docs always has a file behind it.
2. **Compare per-unit, not totals.** Whole-run wall clock on a laptop varies with
   thermals; `mandara-config` taking 101 s versus 29 s does not. The per-unit
   table is the signal.
3. **Record on every phase that touches the build graph** (a profile change, a
   feature gate, a crate split) into the same baseline page, with the date and
   the crate measured.
4. **No hard gate yet.** When there is a stable runner, the first budgets should
   come from the measurements above — check time for `-p mandara-compositor`
   and `-p mandara-app`, not a whole-workspace number.

`cargo xtask timings` exists for step 3, so a measurement is a command rather
than a hand-transcribed table. It has no CI wiring on purpose: the plan says not
to fail builds on noisy wall clock.
