# Media, wallpaper and the frame boundary (P2-007 … P2-009)

> **Status:** Phase 2 design, with the one concrete refactor specified in
> enough detail to implement without re-deciding anything. Measured claims
> only: package counts from `cargo tree -e normal,build`, import sites from
> grep.

## P2-007 — What the three media crates own today

| Crate | Owns | Depends on | Lines | Pkgs |
|---|---|---|---:|---:|
| `mandara-media` | WebM/Matroska + IVF **demuxing**, AV1 **decoding** (rav1d), YUV→BGRA/RGBA (whole frame or crop → caller buffer), threaded players and looping frame streams, first/representative stills | rav1d, image, libc, tracing | 2,633 | 55 |
| `mandara-wallgen` | Twelve procedural wallpaper styles, OKLab palettes, recipes (TOML), row-parallel rendering, lossless WebP output, **and AV1 video loops** | webp, image, palette, serde, toml, i18n, **services** | 7,062 | 506 |
| `mandara-webp` | Lossless VP8L encoding, no dependencies | — | 782 | 1 |

### The split is by direction, not by capability

```
    decode            mandara-media            rav1d  →  YUV  →  BGRA/RGBA
    encode            mandara-services::recording          rav1e  →  YUV  →  WebM
                                 ^
                                 └── mandara-wallgen imports 2 types from here
```

Both halves are "the video pipeline", they live in different crates, and the
*average* direction of the dependencies is backwards:

- `mandara-wallgen → mandara-services`: one file, `src/video.rs`, imports
  `mandara_services::recording::{SinkOptions, VideoSink}` — **two types**, and
  they cost 497 of its 506 packages.
- `mandara-theme → mandara-media`: one call, `material.rs`'s
  `representative_frame(path)` for colour extraction out of a video wallpaper.
  35 packages (the AV1 decoder) ride along into `mandara-config`,
  `mandara-compositor`, `mandara-core` and everything above them.
- `mandara-media`'s own `examples/clipgen` reaches *back* into
  `mandara_services::recording::WebmWriter` as a dev-dependency, which is the
  same inversion seen from the other side.

## P2-008 — Move the sink into `mandara-media`

### What moves (exact inventory, from `crates/mandara-services/src/recording.rs`)

| Item | Lines | Kind |
|---|---:|---|
| `SinkOptions` + `VideoSink` (`create`, `size`, `frames`, `last_at`, `push_yuv420`, `push_yuv420_10`, `push_rgb`, `push_rgb16`, `finish`) | ~230 | rav1e encoder + mux orchestration |
| `WebmWriter` (`create`, `write_frame`, `finish`) | ~80 | WebM/EBML muxing |
| `to_yuv420`, `rgb16_to_yuv420_10` | ~140 | RGB → YUV conversion (the mirror of `media::yuv`) |
| `encode_size`, `encode_size_within` | ~25 | fit-to-budget arithmetic used by both |
| `default_path` | ~10 | `$XDG_VIDEOS` default |

**What stays in `mandara-services::recording`** (the part that is real system
integration): `RecordOptions`, `Recording`, `start`, and the `backend`, `plan`,
`history` and `session` submodules — detecting `gpu-screen-recorder`, composing
its command line, where files go, recent-recording history, and the UI-facing
session state.

### Why this direction and not the other

- `mandara-media` already owns the *other* half of the same maths (`yuv.rs`
  converts YUV→RGB; the sink does RGB→YUV) and already owns WebM (as a
  demuxer). Putting both halves in one crate makes the pixel conventions
  checkable in one place (see P2-009).
- The dependency direction becomes `services → media`, which matches every
  other crate in the graph, and lets `mandara-wallgen` depend on the 55-package
  crate instead of the 504-package one.
- `mandara-media` gains `rav1e` (51 packages, mostly already in the tree via
  services). Its closure becomes roughly *55 + the rav1e part it does not
  already have*; `mandara-wallgen` falls from **506 to about 100**.

### Migration with zero consumer churn

1. Add `mandara-media/src/sink.rs` (the table above), exported from `lib.rs`.
2. Add `rav1e` to `mandara-media`, keep it out of the decode-only path via a
   feature only if P2-010 makes it worth splitting the crate's users.
3. In `mandara-services::recording`, replace the moved code with
   `pub use mandara_media::sink::{…};` for **every** public name. All ~14 existing
   call sites (`mandara-ui/src/plugins/screenshot/record.rs`,
   `mandara-studio/src/app/recorder_row.rs`, `registry/recorder_settings.rs`,
   `mandara-services` examples) keep compiling unchanged.
4. `mandara-wallgen/src/video.rs`: change the import to `mandara_media::sink`,
   drop `mandara-services` from `Cargo.toml`.
5. `mandara-media/examples/clipgen`: import from the crate itself; drop the
   `mandara-services` dev-dependency.
6. `mandara-services`: add `mandara-media` to `[dependencies]`.

### Verification (in the commit that does it)

```bash
cargo tree -p mandara-wallgen -e normal,build --prefix none --format '{p}' \
  | awk '{print $1}' | sort -u | wc -l        # 506 before, ~100 after
cargo check -p mandara-media -p mandara-wallgen
cargo check -p mandara-services               # the expensive one: 504 packages
cargo test -p mandara-media                   # decode + sink round-trip
```

Keep `mandara-theme → mandara-media`: after this move the edge still exists, but
it is now consistent (a low-level crate using another low-level crate), and the
35 packages it costs are the price of colour extraction from video wallpapers,
which the wallpapers feature genuinely needs. If Phase 7 (Zig kernels) ever
touches YUV conversion, this is the seam it would slot behind.

## P2-009 — The frame-processing contract

This is the boundary every future benchmark and any optional accelerated kernel
must respect. It is written from the current types; the contract does not change
when the sink moves.

### Decoded frames (`mandara_media::yuv::YuvFrame`)

| Field | Meaning |
|---|---|
| `width`, `height` | Luma pixels (chroma is derived from `layout`) |
| `layout` | `I400` (mono), `I420` (4:2:0), `I422`, `I444` |
| `y`, `u`, `v` | Borrowed `&[S]` planes, **samples not bytes**; `u`/`v` are empty for `I400` |
| `y_stride`, `uv_stride` | **In samples**, may exceed the visible width (decoders pad) |
| `bits` | 8, 10 or 12 |
| `full_range` | limited (16–235) vs full (0–255) |
| `matrix` | `Bt709`, `Bt601`, `Bt2020` (luma weights live here) |

`S` is `u8` or `u16` (`Sample`). Ownership: **borrowed from the decoder**
(`Picture`), which owns the allocation and releases it when the last `Arc`
drops. Nothing in the pipeline copies a plane to hand it to a consumer.

### Destination buffers (`Target`)

| Field | Meaning |
|---|---|
| `data` | `&mut [u8]`, **caller-owned** |
| `width`, `height` | Pixels to write |
| `stride` | **Bytes** per row (≥ `width * 4`) |
| `order` | `Bgra` or `Rgba` — packed 4-byte pixels, **alpha is always `0xFF`** |

The length check is explicit: `stride * (height - 1) + width * 4`, so a short
buffer is rejected rather than overrun. Conversion is integer fixed-point in
horizontal bands across cores (`convert_region(…, threads)`); sampling is
`Direct`, `Half` (2×2 luma box) or `Nearest` (`sampling(crop, dw, dh)` derives
it). Written regions are exactly the requested crop — a caller may convert into
a sub-rectangle of a larger buffer.

### Encoded frames (`mandara_media::sink`, after P2-008)

| Entry point | Input | Notes |
|---|---|---|
| `push_yuv420(y, u, v, at)` | Planar 8-bit 4:2:0, **tightly packed** | The cheapest path; what wallgen and the recorder use |
| `push_yuv420_10(y, u, v, at)` | Planar 10-bit in `u16` | HDR-ish path |
| `push_rgb(rgb, at)` / `push_rgb16(rgb16, at)` | Packed RGB | Converted internally through `rgb16_to_yuv420_10` |

Sink ownership: the sink owns the encoder context, the muxer and the output
file; the caller owns each frame buffer and may reuse it immediately after the
call returns (the data is consumed synchronously). Frames must arrive with
monotonically increasing `at`; the muxer writes timestamps, not frame numbers.

### Colour convention, stated once

- Luma coefficients come from the stream's `matrix`, never assumed: BT.601 for
  SD, BT.709 and BT.2020 for HD/UHD.
- Range is per-stream (`full_range`), never assumed.
- Chroma siting is the decoder's; the converter samples the centre of each
  chroma sample (nearest), and `Half` averages a 2×2 luma box — there is no
  separate chroma upsampling filter, deliberately, so the cost stays O(pixels).
- No colour management: BT.2020 content is converted to sRGB-ish 8-bit without
  a tone map. That is a known limitation, and it is the same before and after
  any refactor described here.

### What this contract means for later phases

- **Phase 7 (Zig kernels):** the acceleration seam is
  `convert_region(dst, crop, threads)` and the sink's `push_yuv420*`. Both take
  caller-owned buffers with explicit strides, so a C ABI wrapper needs no
  lifetime gymnastics — this is the "narrow, data-oriented kernel" the plan asks
  for, and it is already shaped that way.
- **Phase 6/8 benchmarks:** the same two functions are what to measure. A frame
  time claim is meaningless without stating `layout`, `bits`, resolution and
  thread count.
- **`mandara-theme`:** colour extraction reads `representative_frame`'s RGBA
  `image::RgbaImage`, so it is deliberately at arm's length from the frame
  contract. That stays.
