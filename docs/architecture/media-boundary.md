# Media, wallpaper and the frame boundary (P2-007 … P2-009)

> **Status:** Phase 2 design **and implemented** for P2-008. The AV1 sink moved
> from `mandara-services::recording` to `mandara_media::sink`, behind a feature
> that decode-only consumers turn off. Measured effect: `mandara-wallgen`
> 506 → **119** packages, with no consumer edits.
>
> Measured claims only: package counts from `cargo tree -e normal,build`,
> import sites from grep, tests run as listed at the end.

## P2-007 — What the three media crates own today

| Crate             | Owns                                                                                                                                                                                     | Depends on                                            | Lines | Pkgs |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------- | ----: | ---: |
| `mandara-media`   | WebM/Matroska + IVF **demuxing**, AV1 **decoding** (rav1d), YUV→BGRA/RGBA (whole frame or crop → caller buffer), threaded players and looping frame streams, first/representative stills | rav1d, image, libc, tracing                           | 2,633 |   55 |
| `mandara-wallgen` | Twelve procedural wallpaper styles, OKLab palettes, recipes (TOML), row-parallel rendering, lossless WebP output, **and AV1 video loops**                                                | webp, image, palette, serde, toml, i18n, **services** | 7,062 |  506 |
| `mandara-webp`    | Lossless VP8L encoding, no dependencies                                                                                                                                                  | —                                                     |   782 |    1 |

### The split is by direction, not by capability

```
    decode            mandara-media            rav1d  →  YUV  →  BGRA/RGBA
    encode            mandara-services::recording          rav1e  →  YUV  →  WebM
                                 ^
                                 └── mandara-wallgen imports 2 types from here
```

Both halves are "the video pipeline", they live in different crates, and the
_average_ direction of the dependencies is backwards:

- `mandara-wallgen → mandara-services`: one file, `src/video.rs`, imports
  `mandara_services::recording::{SinkOptions, VideoSink}` — **two types**, and
  they cost 497 of its 506 packages.
- `mandara-theme → mandara-media`: one call, `material.rs`'s
  `representative_frame(path)` for colour extraction out of a video wallpaper.
  35 packages (the AV1 decoder) ride along into `mandara-config`,
  `mandara-compositor`, `mandara-core` and everything above them.
- `mandara-media`'s own `examples/clipgen` reaches _back_ into
  `mandara_services::recording::WebmWriter` as a dev-dependency, which is the
  same inversion seen from the other side.

## P2-008 — Move the sink into `mandara-media` (done)

### Result, measured

| Crate              | Before |   After | Note                                                              |
| ------------------ | -----: | ------: | ----------------------------------------------------------------- |
| `mandara-wallgen`  |    506 | **119** | no longer depends on `mandara-services` at all                    |
| `mandara-media`    |     55 |      94 | `+rav1e`, kept behind the `encode` feature                        |
| `mandara-theme`    |     87 |  **87** | unchanged: it depends on media with `default-features = false`    |
| `mandara-services` |    504 |     504 | gained `mandara-media`, lost `rav1e` (it came back through media) |

The last two rows are the interesting ones. Moving the encoder into
`mandara-media` alone would have pushed `rav1e` (51 packages) into
`mandara-theme` and therefore into `mandara-config`, `mandara-compositor` and
`mandara-core` — the same contamination in the other direction. The fix is one
feature:

```toml
# mandara-media
[features]
default = ["encode"] # the shipped build records and renders
encode = ["dep:rav1e"] # the sink and the WebM muxer
```

`mandara-theme` takes `mandara-media = { …, default-features = false }`, so a
palette engine never compiles an encoder, while `mandara-services` and
`mandara-wallgen` get the default. Cargo unifies features upward, so the shell
build still has the sink.

### What moved (exact inventory)

From `crates/mandara-services/src/recording.rs` to
`crates/mandara-media/src/sink.rs` (592 lines, with its tests):

| Item                                                                                                                                    | Kind                                              |
| --------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| `SinkOptions`, `VideoSink` (`create`, `size`, `frames`, `last_at`, `push_yuv420`, `push_yuv420_10`, `push_rgb`, `push_rgb16`, `finish`) | rav1e encoder + mux orchestration                 |
| `WebmWriter` (`create`, `write_frame`, `finish`), `vint`, `el`, `uint`                                                                  | WebM/EBML muxing                                  |
| `to_yuv420`, `rgb16_to_yuv420_10`                                                                                                       | RGB → YUV conversion (the mirror of `media::yuv`) |
| `encode_size`, `encode_size_within`                                                                                                     | fit-to-budget arithmetic                          |
| `MIN_FPS`, `MAX_FPS`, `RECORD_QUANTIZER`, `RECORD_MIN_QUANTIZER` and the encoder constants                                              | tunables                                          |
| the whole `mod tests` block (mux round-trip, 8/10-bit RGB sink, YUV levels, vint, sizes)                                                | tests                                             |

**What stayed in `mandara-services::recording`** (373 lines): `RecordOptions`,
`Recording`, `start`, the capture→encode thread loop, `default_path` (XDG
videos, a service concern), and the `backend`, `plan`, `history` and `session`
submodules — backend detection, command composition, history and UI state.

### Compatibility

`recording` re-exports every name the move took away:

```rust
pub use mandara_media::sink::{MAX_FPS, MIN_FPS, RECORD_MIN_QUANTIZER,
    RECORD_QUANTIZER, SinkOptions, VideoSink, WebmWriter, encode_size,
    encode_size_within, rgb16_to_yuv420_10, to_yuv420};
```

So `recording::backend`, `recording::plan` (which uses `super::RECORD_QUANTIZER`),
the Studio recorder rows and the screenshot plugin's record flow compile
unchanged. The only two callers that changed are the ones that were reaching
across the boundary in the first place: `mandara-wallgen/src/video.rs` and
`mandara-media/examples/clipgen`.

One behaviour change: encoder failures are now plain technical English from
`mandara-media` ("video encoder failed: …"), because a low-level crate has no
catalog. Everything a user sees through a panel still goes through the UI's own
strings.

### Verification actually run

```bash
cargo check -p mandara-media -p mandara-theme -p mandara-wallgen
cargo check -p mandara-services --all-targets      # 504 packages, ~2 min
cargo check -p mandara-config -p mandara-compositor -p mandara-core
cargo test  -p mandara-media                       # 27 + 8 pass, incl. the moved sink tests
cargo test  -p mandara-wallgen                     # 30 + 13 pass
```

`mandara-ui`, `mandara-studio` and `mandara-greeter` were not rebuilt: they use
`recording::backend`/`history`/`plan`/`session` only (checked by grep), none of
which moved.

## P2-009 — The frame-processing contract

This is the boundary every future benchmark and any optional accelerated kernel
must respect. It is written from the current types; the contract does not change
when the sink moves.

### Decoded frames (`mandara_media::yuv::YuvFrame`)

| Field                   | Meaning                                                                     |
| ----------------------- | --------------------------------------------------------------------------- |
| `width`, `height`       | Luma pixels (chroma is derived from `layout`)                               |
| `layout`                | `I400` (mono), `I420` (4:2:0), `I422`, `I444`                               |
| `y`, `u`, `v`           | Borrowed `&[S]` planes, **samples not bytes**; `u`/`v` are empty for `I400` |
| `y_stride`, `uv_stride` | **In samples**, may exceed the visible width (decoders pad)                 |
| `bits`                  | 8, 10 or 12                                                                 |
| `full_range`            | limited (16–235) vs full (0–255)                                            |
| `matrix`                | `Bt709`, `Bt601`, `Bt2020` (luma weights live here)                         |

`S` is `u8` or `u16` (`Sample`). Ownership: **borrowed from the decoder**
(`Picture`), which owns the allocation and releases it when the last `Arc`
drops. Nothing in the pipeline copies a plane to hand it to a consumer.

### Destination buffers (`Target`)

| Field             | Meaning                                                             |
| ----------------- | ------------------------------------------------------------------- |
| `data`            | `&mut [u8]`, **caller-owned**                                       |
| `width`, `height` | Pixels to write                                                     |
| `stride`          | **Bytes** per row (≥ `width * 4`)                                   |
| `order`           | `Bgra` or `Rgba` — packed 4-byte pixels, **alpha is always `0xFF`** |

The length check is explicit: `stride * (height - 1) + width * 4`, so a short
buffer is rejected rather than overrun. Conversion is integer fixed-point in
horizontal bands across cores (`convert_region(…, threads)`); sampling is
`Direct`, `Half` (2×2 luma box) or `Nearest` (`sampling(crop, dw, dh)` derives
it). Written regions are exactly the requested crop — a caller may convert into
a sub-rectangle of a larger buffer.

### Encoded frames (`mandara_media::sink`, after P2-008)

| Entry point                                   | Input                                  | Notes                                                |
| --------------------------------------------- | -------------------------------------- | ---------------------------------------------------- |
| `push_yuv420(y, u, v, at)`                    | Planar 8-bit 4:2:0, **tightly packed** | The cheapest path; what wallgen and the recorder use |
| `push_yuv420_10(y, u, v, at)`                 | Planar 10-bit in `u16`                 | HDR-ish path                                         |
| `push_rgb(rgb, at)` / `push_rgb16(rgb16, at)` | Packed RGB                             | Converted internally through `rgb16_to_yuv420_10`    |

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
