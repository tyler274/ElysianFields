# Solari 0.20 + DLSS 5 Native Neural-PT Policy

Clean-room, zero-`unsafe`, `wasm32`-clean policy module in
`crates/ef-solari-lighting/src/dlss5_neural_policy.rs`.

## Guarantees

1. **Upstream Policy Alignment** (`validate_solari_dlss5_policy`): Reuses
   `crate::policy::validate_policy`, `UPSTREAM_UNIFIED_RESERVOIR_BYTES` (`48`),
   and `ef_shader_lab::dlss5_neural_pt` semantic class (`0..=7`) and style-lock
   BPS (`0..=10_000`) validators. Hard-bans spatial radius halving and bounds
   fixed-point exposure to `-16_000..=16_000` mEV.
2. **Mobile/WebGPU Fallback** (`resolve_solari_dlss5_mode`): Selects
   `NativePbrFallback` whenever running on Mobile/WebGPU or without hardware
   RT/neural compute support.

## Verification

- `cargo fmt -p ef-solari-lighting -- --check`
- `cargo clippy -p ef-solari-lighting --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-solari-lighting --offline --locked`
- `cargo test -p ef-solari-lighting --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify scalar policy
bounds and mobile/WebGPU fallback selection.
