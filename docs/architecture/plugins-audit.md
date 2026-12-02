# Built-in plugins: inventory and boundaries (Phase 5)

> **Status:** Phase 5 audit and decisions. The inventory is extracted from the
> source (registrations, line counts, `.opt_in()` and timer-ish call sites), not
> from the documentation.
>
> The headline: the plugin **model** is already in good shape — host contract
> separate from implementations, idle work gated per plugin and covered by
> tests. The remaining questions are about _compile_ coupling, and the measured
> answer is that splitting plugins into crates or features would not pay.

## P5-001 — Inventory

**88 built-in plugins, 52 of them opt-in, ~112,000 lines.** That is the
documentation's number and it checks out: `PluginManifest::builtin(` appears 75
times in `crates/mandara-ui/src`, and 13 more registrations are hidden behind
the one `desktop_plugins::plugin()` helper, so 75 + 13 = 88. `register_builtin`
calls 100 module `register` functions, because a module can register several
plugins (and `core_commands` registers commands rather than plugins).

Everything lives in `crates/mandara-ui/src/plugins/` (84 modules plus the shared
`mod.rs`, `external.rs` for third-party hosts, and `bar_chip.rs`).

### By size, and by what makes them expensive

| Domain             | Largest examples (lines)                                                                                                          | Notes                                                                                                 |
| ------------------ | --------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| Desktop & dock     | `dock` 8,503 (10 files), `stash` 4,994 (11), `desktop_edit` 1,521, `main_menu` 1,244, `tiles` 113                                 | The dock is the single biggest plugin and the most stateful (magnification, stacks, Trash, auto-hide) |
| Session & system   | `lock` 5,034 (8), `powerctl` 3,614 (7), `power` 1,898, `resources` 1,877, `services` 1,636, `processes` 1,482, `system_admin` 926 | Privileged paths: PAM, polkit, power, keyring                                                         |
| Media              | `media` 1,587, `radio` 2,561 (5), `quran` 3,539 (5), `soundscapes` 683, `sound_themes` 284                                        | `quran`/`radio` decode audio (`symphonia`), all through `mandara-services`                            |
| Feeds & web        | `feeds` 2,554 (6), `reddit` 2,811 (9), `home_assistant` 279, `weather` 1,095, `wallhaven` 16                                      | Network is a capability, brokered by services                                                         |
| Productivity       | `clipboard` 1,793, `notes` 1,268, `todo` 1,173, `pomodoro` 243, `breaks` 879                                                      | Local state only                                                                                      |
| Information        | `clock` 281, `calendar` 353, `world_clock` 1,310, `net_speed` 1,276, `uptime` 699, `mini_stats` 184, `bar_chip` 333               | Cheap, high-frequency rendering                                                                       |
| Apps & maintenance | `app_installer` 969, `updates` 1,695, `backups` 1,459 (8), `crashes` 847, `containers` 2,045, `drives` 1,299                      | Mostly act through pkexec helpers                                                                     |
| Developer & AI     | `git_repos` 808, `ci` 820, `ports` 914, `local_ai` 1,176, `diagnostics` 502                                                       | `local_ai` is the only plugin touching the inference cluster                                          |

Opt-in (52) is the project's answer to niche or faith-specific features:
`quran`, `hadith`, `jannah`, `prayer`, `authenticator`, `keepassxc_prompt`,
`radio`, `reddit`, `containers`, `backups`, `dock`… They are compiled in either
way; opt-in is a runtime default, not a build variant.

### Which plugins import something heavy

None import a heavy dependency that is not already reachable through
`mandara-services`:

| Plugin                                    | What it uses                                          | Already in the graph?   |
| ----------------------------------------- | ----------------------------------------------------- | ----------------------- |
| `quran`, `radio`                          | `symphonia` (MP3/AAC/Vorbis)                          | yes, `mandara-services` |
| `local_ai`                                | candle + tokenizers (through services' command agent) | yes                     |
| `wallpaper_depth`                         | `mandara-services::depth_model` (tract)               | yes                     |
| `feeds`, `reddit`, `weather`, `wallhaven` | `ureq`/`serde_json` through services                  | yes                     |
| `wallpaper_generator`                     | `mandara-wallgen` (119 packages since P2-008)         | yes                     |

## P5-002 — Host and implementations are already separate

- **Contract and runtime:** `crates/mandara-plugins` — manifests, registry,
  `CommandSpec`, lifecycle, the wasmtime host and the WIT contract. It does not
  depend on `mandara-ui`, and since Phase 2 it does not depend on
  `mandara-services` either: the two verdict types and the archive predicate it
  needs live in `mandara-vet`, which took the host from **617 to 352 packages**
  without touching a single call site.
- **Implementations:** `crates/mandara-ui/src/plugins/` — 88 plugins that build
  GPUI views and register commands.
- **Consumers:** `mandara-app` composes them; `mandara-studio` reads the registry
  for the plugin store.

There is no circular reference: a plugin implementation never reaches into the
host's internals beyond the public `PluginManifest`/`PluginInstance` API, and the
host never calls a specific plugin. Nothing to change here.

## P5-003 — Grouped crates or plugin-group features: rejected

The proposal would be to compile plugin groups separately (or gate them behind
`mandara-ui` features) so a developer iterating on, say, the clock does not pay
for the dock.

Measured reality:

- All 88 plugins are inside `mandara-ui`, whose build is **661 packages**:
  `gpui` (232), `mandara-services` (504), `mandara-config` (135) and the rest.
- **No plugin group has a heavy dependency of its own** (table above). Moving
  `quran`, `radio` or `local_ai` into their own crate would move _source_, not
  dependencies: each new crate would still depend on `gpui` and
  `mandara-services`.
- A plugin-group _feature_ would remove code from the binary but not a single
  dependency, so `cargo check`/`build` time for the shell is unchanged; only the
  link and the image size would move, and the shipped build has them all on.

So a plugin crate would trade one coherent, well-tested compile unit for several
that change together (566 of the 1,216 recent commits touch `mandara-ui`). The
honest win for iteration is the one already documented: `cargo check -p
mandara-ui` for type errors, and the reduces below.

### What _would_ change this

- A plugin that needs a heavy dependency nothing else uses (a GPU renderer, a
  codec, a protocol crate). None does today.
- A plugin that a distribution wants to ship off. The plan's rule is that
  optional _capabilities_ are gated, not optional _widgets_; a clock costs no
  dependency.

## P5-004 — Idle behaviour: the rule is implemented and pinned by tests

The project rule is "nothing resident while idle: no timers or polling while a
surface is hidden; load data when a plugin is first shown, not when it
registers". The implementation lives in `crates/mandara-ui/src/hub.rs`:

- **Shared services start only for plugins that are on.** `PluginServices::wanted`
  decides per plugin: `clipboard` (history), `sampler` (the CPU/memory loop for
  `resources` and `processes`) and `weather` (network requests, and only when the
  forecast is actually shown somewhere — bar, sidebar or desktop clock).
- **Each service is stopped when its plugin is switched off**, so an off plugin
  keeps nothing running and holds nothing resident.
- **Tests pin the invariant**: `off_plugins_run_no_hub_services` and
  `weather_runs_only_where_it_is_shown` in `hub.rs` fail if a disabled plugin
  ever starts a service.
- **Timers are opt-in by design**: sampling runs at `resources::sample_every`
  (a config value), reads two small procfs files on the shared background
  executor, and the loop's task is dropped to stop it.
- **Third-party plugins declare `refresh-ms`** (the WIT export); the host uses
  the longest the plugin asks for, and the plugin is only rendered while shown.

Static limitation, stated plainly: the _number_ of timer-ish call sites (the
inventory above counts them per module) says nothing about idle CPU. Proving
"no avoidable background work" needs the runtime workload **W7
(plugin-heavy)** from [the baseline](../performance/baseline-2026-12-01.md),
which is still unmeasured. Until then this phase can only claim the mechanism
and its tests, not a coefficient.

## P5-005 — Migrating built-ins to WebAssembly: rejected

- The Wasm path exists for **isolation and independent updates** of third-party
  code (sandboxed, per-call time budget, a trap disables only that plugin). A
  built-in plugin gains neither: it is already in-process, reviewed with the
  shell, and shipped with it.
- The cost is real and measurable in the wrong direction: a Wasm plugin crosses
  the host boundary for every settings read and every render, cannot share the
  shell's `Hub` state, and needs its own declarative view tree. For an 88-plugin
  bar that is per-frame overhead to buy isolation nobody needs.
- Privileged plugins (lock screen, polkit, keyring, power) must stay native:
  they exist precisely to be inside the trust boundary and behind explicit
  capability checks.

Keep Wasm for what it is for: `plugins/examples/moon-phase` and the marketplace.

## P5-006 — Tests and documentation that already exist

| Concern                                               | Where                                                           |
| ----------------------------------------------------- | --------------------------------------------------------------- |
| Registration cost (startup budget)                    | `crates/mandara-ui/tests/startup_budget.rs`                     |
| Allocation behaviour per plugin surface               | `tests/plugin_allocations.rs`, `…_allocations.rs` family        |
| Host policy, permissions, crash isolation             | `crates/mandara-plugins/tests/extension.rs`, `src/extension.rs` |
| Compliance vetting (broken / malicious / placeholder) | `crates/mandara-plugins/src/vet.rs`, `tests/vet.rs`             |
| Marketplace install → load                            | `crates/mandara-plugins/tests/marketplace.rs`                   |
| Idle services                                         | `hub.rs` tests                                                  |
| Authoring guide and design standard                   | [PLUGINS.md](../../PLUGINS.md)                                  |

The gap is not tests for the host; it is per-plugin regression coverage. Plugins
are exercised through the widget gallery and the sandbox screenshots, which is a
visual check, not an assertion. A worthwhile follow-up is one smoke test per
plugin that registers it, builds its view with an empty Hub, and asserts it does
not panic — cheap to write, and it catches the class of bug that currently only
a manual sandbox run finds.
