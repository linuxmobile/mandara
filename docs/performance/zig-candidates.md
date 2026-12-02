# Zig kernels: measured candidates and the decision (Phase 7)

> **Status:** Phase 7 closed **without a pilot**, on measurements rather than
> preference. Both ranked candidates are off the critical path, so the plan's
> own gate ("proceed only if a clear opportunity remains") fails before any Zig
> code is written.
>
> Everything below was measured on this machine: AMD Ryzen 7 5700U (8C/16T),
> `dev` profile — which builds `mandara-media` and `rav1d` at `opt-level 3` by
> design (`Cargo.toml`), so these are honest throughput numbers, not debug ones.

## P7-001 / P7-002 — The candidates, profiled

### Candidate 1: YUV → BGRA conversion (`mandara_media::yuv`)

The plan's first candidate. Measured with the crate's own bench
(`examples/decode_bench.rs`) over a 120-frame 1280×720 AV1 clip:

| Decoder | Output |    Decode | Decode + convert |        Conversion |
| ------- | ------ | --------: | ---------------: | ----------------: |
| full    | 1:1    | 156.1 fps |        117.1 fps | **2.13 ms/frame** |
| full    | half   | 159.3 fps |        114.9 fps | **2.43 ms/frame** |
| lite    | 1:1    | 180.3 fps |        130.6 fps | **2.11 ms/frame** |
| lite    | half   | 183.6 fps |        126.4 fps | **2.47 ms/frame** |

Three findings, all useful beyond this phase:

1. **The conversion is not on the critical path.** The pipelined figure equals
   the decode figure in every row (156.1 vs 156.1 fps): in the real player the
   conversion of frame _n_ overlaps the decode of frame _n+1_, so it costs
   nothing in wall time. A faster kernel would raise "decode + convert" on a
   sequential microbenchmark and change nothing a user sees.
2. **Is it compute- or bandwidth-bound?** 1280×720 is 0.92 Mpixel; writing
   4 bytes per pixel in 2.13 ms is ≈ 1.7 GB/s of stores plus ~1.2 GB/s of reads,
   ≈ 3 GB/s against a laptop's tens of GB/s of theoretical bandwidth. It is
   compute-bound, so SIMD _could_ speed it up by perhaps 2–3× — which is exactly
   why the pipelining result matters more than the kernel speed.
3. **"Half resolution to save CPU" does not save conversion time** (2.43 ms vs
   2.13 ms): the 2×2 luma box filter costs more than the pixels it saves. Half
   resolution still helps — with upload and VRAM, not with conversion.

### Candidate 2: procedural wallpaper rasterization (`mandara-wallgen`)

Measured with the crate's own `examples/sizes` at 1920×1080 (render + lossless
WebP encode, row-parallel across all cores):

| Style    | Dither |       Time |  Output |
| -------- | -----: | ---------: | ------: |
| `aurora` |      0 | **428 ms** | 452 KiB |
| `aurora` |    100 | **481 ms** | 692 KiB |

That is a **background job**, run when a wallpaper is generated (or by the
generator's schedule), at half a second for a full-HD wallpaper. Nobody waits on
it interactively, and a 2× faster kernel would move a one-off 481 ms job to
241 ms — invisible next to the encode and the disk write.

## P7-003 — Candidate ranking, with the gate applied

| Rank | Candidate               | On the critical path?                     | Verdict            |
| ---: | ----------------------- | ----------------------------------------- | ------------------ |
|    1 | YUV → BGRA conversion   | No — overlapped with decode in the player | Not worth a kernel |
|    2 | Wallpaper rasterization | No — 0.4–0.5 s background job             | Not worth a kernel |
|    3 | WebP encoding           | Shares the same background job            | Not worth a kernel |

The plan's exclusions also stand: no AV1 codec (rav1d/rav1e are mature ports
with SIMD of their own), no ONNX/Candle inference, no compositor drivers, no
application logic.

## Decision

**No Zig pilot.** Recorded here instead of in
`docs/architecture/decisions/ADR-zig-kernels.md`, because there is nothing to
decide: no candidate passed the profiling gate, so the toolchain that would have
been pinned (`zig` in Nix, CI, release packaging and the target triples) is not
introduced at all.

### What would reopen it

- A frame-processing path that is **latency-bound per frame** rather than
  pipelined — for example a real-time wallpaper effect that cannot overlap
  decoding, or a capture path that must convert before the next frame arrives.
- A conversion that measurably dominates a profile: if `perf` on a real session
  shows `yuv::convert_region` above a few percent of a core at idle or during
  playback, that is the signal. Phase 0's runtime workloads (W6 video wallpaper)
  are where it would show up.
- The same test on a machine without 16 threads: a 2-core laptop spends
  proportionally more time in a threaded kernel, and the pipelining headroom
  shrinks. Re-measure before assuming this conclusion holds everywhere.

### What this saves

A second toolchain in build, Nix, CI and release; a `#[repr(C)]` FFI contract
with its own safety story; and a permanent maintenance cost for a kernel that
today hides behind work it does not control.

## Phase 7 exit criteria

| Criterion                                                  | State                                                                                     |
| ---------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| The target was selected from profiling, not preference     | Yes — two candidates measured with the project's own benches                              |
| Optimized Rust was used as the baseline                    | Yes — `dev` builds `mandara-media`/`rav1d` at `opt-level 3`; numbers above are that build |
| FFI ownership and error handling are documented and tested | Not applicable: closed before an FFI contract                                             |
| CI/Nix/release builds work on supported targets            | Unchanged: no Zig added                                                                   |
| End-to-end measurements justify keeping Zig                | No — they justify not starting                                                            |
