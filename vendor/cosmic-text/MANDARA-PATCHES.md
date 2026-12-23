# Mandara patches to cosmic-text

Mandara builds cosmic-text from this folder (`[patch.crates-io]` in the
workspace `Cargo.toml`). Upstream is cosmic-text 0.19.0; every change here is
Mandara's, marked `Mandara patch` in the source.

## Variable-font axes

Upstream applies only `wght` (and `wdth` through the face's stretch) to a
variable font: `Attrs` has no place for other axis coordinates, so `opsz`,
`GRAD`, `ROND`, `slnt` and font-specific axes never reach shaping or
rasterization.

- `src/attrs.rs`: `VariationTag`, `Variation`, `FontVariations` and
  `VariationId` (an exact, hashable identity of a coordinate set);
  `Attrs` and `AttrsOwned` carry `font_variations`.
- `src/font/mod.rs`: a `Font` keeps its variations and builds its skrifa
  location (so the harfrust shaper instance and the metrics too) from every
  axis, not just `wght`.
- `src/font/system.rs`: the font cache is keyed by `(face, weight,
  variation id)`, and `get_font_by_variation` resolves a glyph cache key back
  to its coordinate set. The set table and the font cache behind it are
  bounded.
- `src/shape.rs`, `src/layout.rs`, `src/glyph_cache.rs`: the variation id
  travels with every shaped and laid-out glyph and into `CacheKey`.
- `src/swash.rs`: the scaler is built from every axis of the face, clamped to
  the face's own ranges (the weight first, then the run's axes).
- `src/font/fallback/mod.rs`: fallback faces load at the run's variations
  too.

Weight, stretch and style keep their own fields and behavior, and an empty
`FontVariations` is the upstream path.
