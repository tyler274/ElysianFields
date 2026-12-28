# Neural Path-Tracing Style Lock and ReSTIR MIS Contracts

Clean-room, zero-`unsafe`, `wasm32`-clean contract module in
`crates/ef-render-pathtrace/src/neural_pt_style_lock.rs`.

## Guarantees

1. **Dual-TLAS ReSTIR PT Reservoir (`48 B`)** (`CompactDualTlasReservoir`,
   `validate_dual_tlas_reservoir`): Compile-time `48`-byte stride assertion,
   explicit ban on spatial radius halving (`spatial_radius_halved == 0`), MIS
   weight ceiling (`<= 10_000` BPS), and valid semantic class / weight checks.
2. **Semantic Material Style-Lock Blend** (`SemanticMaterialGuideClass`,
   `blend_radiance_style_lock_bps_pure`): Covers `Skin`, `Hosiery`, `Velvet`,
   `Satin`, `ClearVinyl`, `Gemstone`, and `Foil` using pure integer `u128`
   convex combinations guaranteed within `[min(base, neural), max(base, neural)]`.
3. **Zero-Proprietary-Blob Backend Policy** (`NeuralPtBackendPolicy`):
   Defaults to `NativeBevySolariNeural` and falls back natively whenever an
   optional external SDK probe reports absent.

## Verification

- `cargo fmt -p ef-render-pathtrace -- --check`
- `cargo clippy -p ef-render-pathtrace --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-render-pathtrace --offline --locked`
- `cargo test -p ef-render-pathtrace --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify convex
energy-conservation bounds and fail-closed reservoir validation.
