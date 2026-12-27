# Clean-Room GemCAD / Gem Cut Studio Engine (`bevy-gemcut-core`)

`crates/bevy-gemcut-core` is an upstreamable, pure-Rust, `#![forbid(unsafe_code)]`,
`wasm32`-clean library for faceted gemstone CAD, physical optical simulation,
angle optimization, and 3D mesh export. It depends solely on `serde`,
`serde_json`, and `thiserror`.

## Modules

- `format.rs`
  - GemCAD `.asc` parser and serializer (`GemCad <ver>`, `g`, `y`, `I`, `H`, `F`,
    `a`, `n`, `G`).
  - Clean-room bounds-checked binary `.gem` reader and writer (`GEM1` magic,
    explicit count caps, finiteness checks, strict non-panicking slicing).
  - Minimal pure-Rust Gem Cut Studio `.gcs` XML subset reader and writer with
    entity escaping/unescaping.
- `geometry.rs`
  - Coordinate convention: `+Y` up (table normal `(0, +1, 0)`), `XZ` horizontal
    girdle plane, negative angles (including `-0.0`) facing downward into the
    pavilion hemisphere.
  - Rotational and mirror symmetry expansion with deduplication.
  - 3D Sutherland-Hodgman half-space clipping producing sharp-normal vertices,
    indexed triangles, signed tetrahedral volume, `L/W`, `H/W`, `T/W`, carat
    weight (`volume_mm3 * sg / 200.0`), boundedness, and directed half-edge
    watertightness verification.
- `meetpoint.rs`
  - Exact `d = dot(n, v)` meetpoint solver and three-plane intersection solver.
  - Tangent-ratio refractive-index angle scaler preserving table, girdle, and
    radial girdle meetpoints.
- `concave.rs`
  - Cylindrical concave mandrel specification, cross-section tessellation, and
    trough subtraction helper.
- `export.rs`
  - Wavefront `.obj` (sharp vertex normals), ASCII `.stl`, and little-endian
    binary `.stl` exporters.
- `optics.rs`
  - Twelve real mineral optical profiles (Diamond, Corundum, Quartz, Emerald,
    Garnet, Zircon, Sphene, Moissanite, YAG, Cubic Zirconia, Tourmaline,
    Tanzanite) calibrated to Fraunhofer C/D/F Cauchy dispersion, specific
    gravity, Beer-Lambert RGB absorption, birefringence, and pleochroism.
  - Deterministic analytic convex half-space spectral raytracer (exact
    dielectric Fresnel, native TIR up to 16 bounces, stratified wavelength
    sampling) computing ISO Brightness, COS Brightness, Fire, Scintillation, and
    Windowing.
- `optimizer.rs`
  - Deterministic coordinate pattern-search optimizer over crown and pavilion
    angle offsets preserving radial girdle meetpoints and guaranteeing monotonic
    merit-score improvement.
- `presets.rs`
  - Twelve procedural `.asc` reference cuts: Round Brilliant, Emerald, Asscher,
    Cushion, Marquise, Trillion, Radiant, Princess, Hex Star, 8-Point Star,
    Octagon, and Briolette.
- `formal_proofs.rs`
  - Five bounded zero-escape `#[cfg(kani)]` harnesses covering unit normal norm
    bounds, Fresnel reflectance range `[0.0, 1.0]`, critical-angle monotonicity,
    Beer-Lambert transmittance bounds/monotonicity, and Cauchy dispersion
    monotonicity.

## Verification

Run under `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p bevy-gemcut-core -- --check
cargo clippy --offline -j 2 -p bevy-gemcut-core --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p bevy-gemcut-core
cargo test --offline -j 2 -p bevy-gemcut-core
python3 scripts/check_wall.py
python3 scripts/check_proof_ratchet.py --json
```
