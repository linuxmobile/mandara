# GPUI patches and the GPUI Fast fork (P6-001, P6-002)

> **Status:** Phase 6 investigation, first pass. P6-001 (pin the fork) and
> P6-002 (inventory Mandara's patches) are done to the depth a read-only audit
> allows. **Nothing was built**: no compile of GPUI Fast, no prototype branch.
> Where a classification below is grep-based, it says so and is marked _to
> confirm_.
>
> The point of this page is to make the eventual adopt/reject decision
> (P6-010) about facts instead of enthusiasm.

## P6-001 — The pinned fork

| Item                           | Value                                                                                                                               |
| ------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------- |
| Repository                     | `https://github.com/longbridge/gpui-fast`                                                                                           |
| Revision pinned for evaluation | `main` @ `f0a91cf952678e4d205da1ec189b6d134e975bcd` (2026-12-01)                                                                    |
| Published as                   | crates.io `0.1.0`, described as **experimental**                                                                                    |
| Licence                        | Zed Industries (2022–2025) + Longbridge (2026), `LICENSE`/`LICENSE-APACHE` — Apache-2.0, compatible with Mandara's GPL-3.0-or-later |
| Upstream it forks              | Zed's GPUI at **`a36d4850f3c087bfef8a3552e2e15d72d97efdf4`** (`UPSTREAM` file at the repo root)                                     |
| Mandara currently pins         | Zed `ec86047d67acd6fddd81392f44ed6ebcc6e7f531`                                                                                      |

**This is a fork, not a patch set.** It vendors the Zed crates it needs
(`gpui`, `gpui_linux`, `gpui_wgpu`, `gpui_platform`, `sum_tree`, `collections`,
`refineable`, `util`, …), adds its retained-mode logic in **new files** under
`crates/<crate>/src/fast/`, and keeps hooks in upstream files small on purpose
(`docs/upstream-sync.md` states the rule: "a file we rewrote conflicts on every
sync"). It also ships `compat/gpui-pre*` snapshots of the pre-fork API so its
benchmarks can A/B against upstream.

Their published benchmark (their showcase, not our workloads): −82 % to −88 %
main-thread CPU per frame while scrolling a 243-page gallery, a 5,000-row table
and a 5,000-message list. **That number may not be transplanted to Mandara** —
P6-008 exists precisely to measure our surfaces.

The architectural delta, from `docs/architecture.md`: a view whose dependencies
did not change is not rendered, laid out, prepainted or painted, and its output
is reused from the last frame; changed nested views are spliced into the
previous output. Scroll layers cache GPU tiles. That is the feature Mandara
would be buying, and it is also the thing that makes invalidation correctness
the central risk (P6-007).

## P6-002 — Mandara's patch inventory

45 numbered patches, recorded per tree and marked `Mandara patch` in 38 source
files:

| Tree                | Patches | Files marked | What they are about                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------------------- | ------: | -----------: | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `vendor/gpui`       |      16 |           19 | Rounded content masks, hover without an `id`, transition primitive, image decoders, fractional SDF bounds, frame stop on window close, FreeBSD platform, dropped-view forgetting, large-frame memory release, data drops / typed drags, sort-skipping for already ordered lists                                                                                                                                                                                                                                                               |
| `vendor/gpui_linux` |       8 |            6 | `wl_touch` touchscreens, data drops and typing, whole-pixel surface sizes, fatal protocol error handling, clipboard robustness, window close after connection, draw back-off, idle GPU memory release on a timer                                                                                                                                                                                                                                                                                     |
| `vendor/gpui_wgpu`  |      21 |           13 | Lazy bounding-box path textures, configurable MSAA, present mode / frame-latency knobs, smaller atlases and instance buffers, smaller suballocations, script fallback chain + variable font weights, Vulkan first, colour emoji as a primary font, rounded content masks in the shaders, shared pipelines, native backend features, direct atlas uploads, clipped image quads, transition primitive, hardware before software, OpenGL compatibility, device-loss recovery, releasing idle GPU memory |

`vendor/xkbcommon` (bindings) and `vendor/pure-onnx-ocr` (manifest features)
are unrelated to GPUI and are not affected by any framework decision.

### Compatibility against the fork — first pass

Method: grep the pinned fork revision for the API or behaviour each patch adds.
"Absent" means Mandara's patch is still needed; "present" means it may be
obsolete; "conflict" means the fork rewrote the file the patch lives in.

| Mandara patch                                                                                                    | Fork status                    | Evidence                                                                                                                                                                                                 |
| ---------------------------------------------------------------------------------------------------------------- | ------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Layer-shell surfaces + `set_input_region` (`gpui_linux`)                                                         | **Present**                    | `crates/gpui_linux/src/linux/wayland/layer_shell.rs`, `window.rs:2209 set_input_region` — inherited from upstream, which is where Mandara's pin gets it too                                              |
| Touchscreen `wl_touch` (`gpui_linux` patch 1)                                                                    | **Absent**                     | no `wl_touch`/`WlTouch` anywhere in `crates/gpui_linux/src`; the only `touch` hits are X11 and comments. Still required                                                                                  |
| Rounded content masks (`gpui` patch 1, `gpui_wgpu` patch 9)                                                      | **Absent**                     | no `clip_rounded`/rounded-mask plumbing in `crates/gpui/src/window.rs`; the fork even has an open `fix/rounded-overflow-clipping` branch. Still required, and it touches the paint path the fork rewrote |
| Transition primitive (`gpui` 7/14, `gpui_wgpu` 16)                                                               | **Absent**                     | no `Transition` in `crates/gpui/src/scene.rs` / `window.rs`; the fork has no `transition.rs`. Still required                                                                                             |
| GPU memory knobs: MSAA count, present mode, atlas/instance sizes, suballocations (`gpui_wgpu` 1–5)               | **Conflict**                   | there is no `memory_tuning.rs` in the fork, and `crates/gpui_wgpu/src/fast/` (atlas, bind_groups, dynamic_textures, frame, globals…) is a rewritten renderer. These patches are the highest-risk set     |
| Vulkan before OpenGL (`gpui_wgpu` 7)                                                                             | **Likely obsolete**            | the fork hardcodes `wgpu::Backends::VULKAN \| GL` in `wgpu_context.rs`. _To confirm_                                                                                                                     |
| Colour emoji as a primary font (`gpui_wgpu` 8/11/14)                                                             | **Overlaps**                   | the fork has `is_known_emoji_font` and `fast/emoji_fonts.rs` — a different design for the same problem. _To confirm which parts remain_                                                                  |
| Script fallback chain, variable font weights (`gpui_wgpu` 6)                                                     | Unknown                        | `cosmic_text_system.rs` exists in both trees; needs the patch-by-patch read                                                                                                                              |
| Large-frame memory release, idle GPU memory, device-loss recovery (`gpui` 12, `gpui_linux` 8, `gpui_wgpu` 19/20) | Unknown, likely **conflict**   | they touch the renderer's allocation path, which the retained-mode tile cache also changes                                                                                                               |
| Profiler atomic API (`gpui` 5), image decoders (`gpui` 3), FreeBSD platform (`gpui` 10)                          | Likely **obsolete or trivial** | they are upstream-version adaptations, not behaviour Mandara needs                                                                                                                                       |
| Hover without an `id` (`gpui` 2)                                                                                 | Unknown                        | the fork's last commit on `main` is exactly about hover state ("Keep hover held still through trackpad pointer drift while scrolling")                                                                   |

### What this means for the decision

1. **Adopting the fork is not a dependency bump.** It is re-basing ~44 patches
   onto a different upstream commit _and_ onto a rewritten renderer. The
   `gpui_wgpu` block (21 patches, most about GPU memory) is where the work and
   the risk concentrate: the fork changed the same files for a different reason
   (tile caching) and both changes fight over memory budgets.
2. **The retained-mode design and Mandara's patches pull in opposite
   directions.** Mandara's renderer patches exist to make _unchanged_ frames
   cheap by not allocating (lazy path textures, smaller atlases, idle VRAM
   release). The fork's design exists to make unchanged frames cheap by
   _caching_ them (tiles). Both are legitimate; measuring them separately
   (P6-009) is the only way to know which one Mandara actually needs.
3. **Invalidation correctness is the adoption gate.** Mandara mutates state
   outside GPUI entities in several places (services pushed through channels,
   `Hub` revision counters, hot-reloaded plugin instances looked up per render).
   A framework that skips work unless it can prove nothing changed is only safe
   if every one of those paths notifies. That inventory (P6-003) is the next
   real task, not a benchmark.

## Not done, and why

- **No prototype (P6-004/P6-005).** The plan asks for an isolated branch and
  Studio as the first target; that needs a full GPUI build of a second vendor
  tree on this machine. It also contradicts the ordering the plan sets
  ("preferably Phase 3"): splitting Studio into its own target first makes the
  spike smaller and the rollback cleaner.
- **No Mandara benchmarks (P6-008).** They require the prototype, and the
  workload definitions (W1–W8) have no measured baseline yet.
- **No adoption decision (P6-010).** Nothing here supports one.

The honest summary: the fork is a serious, well-documented project whose
central claim (unchanged frames cost nothing) is exactly the problem Mandara
has, and the price of entry is a renderer patch re-base that we cannot estimate
until someone reads the 21 `gpui_wgpu` patches against the fork's `fast/`
module — one task, in one branch, on one machine, with a rollback path.

## Decision (P6-010)

**No GPUI Fast pilot for this roadmap.** Not a rejection of the framework —
a rejection of a pilot nobody can justify with the evidence available:

- **The patch inventory is the evidence, and it says the delta is 44 items**
  across four domains — layer-shell, input regions, `wl_touch`, rounded clipping
  and the GPU-memory knobs — of which the four Mandara depends on most
  (touch, rounded content masks, transitions, memory hints) are **absent or
  conflicting** in the Fast tree.
- **The trees are not the same upstream.** Fast forks zed at `a36d4850`; Mandara
  vendors `ec86047d`. Every patch has to be re-derived rather than rebased, and
  the sync procedure at that divergence is a per-release cost, not a one-off.
- **The question the pilot would answer cannot be answered cheaply.** It needs
  the same workloads on both frameworks — the workloads W5–W8, which are exactly
  the ones this baseline has not measured yet. A pilot would start by measuring
  the current shell, which is where the work should go first.
- **Re-evaluate when** upstream absorbs layer-shell and the rounded-mask and
  touch patches into the Fast tree _and_ W1–W8 exist for the current shell. Then
  a prototype in Studio (P6-005) is a week, not a quarter.

The patch inventory itself is worth keeping: it is what a future re-evaluation
starts from, and it independently confirmed which Mandara patches are load
bearing.
